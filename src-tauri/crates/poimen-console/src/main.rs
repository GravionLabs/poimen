use std::io::{Read, Write};
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;

use poimen_client::Client;
use poimen_console::cli::{self, Command, USAGE};
use poimen_console::commands;
use poimen_console::remote;
use poimen_console::session::{self, Options, Outcome};
use poimen_console::tty::{LocalTerminal, RawGuard};
use poimen_console::tui::{self, screen::LocalScreen, screen::ScreenGuard};
use poimen_core::machines::MachineConfig;

/// Where the commands go: the local server, or the server of a machine over ssh (#1176).
enum Target {
    Local,
    Machine(Box<MachineConfig>),
}

impl Target {
    fn client(&self) -> Client {
        match self {
            Target::Local => Client::new(poimen_protocol::terminal_socket_path()),
            Target::Machine(m) => remote::client(m),
        }
    }

    /// `POIMEN_TERMINAL_ID` names a terminal of the local server only.
    fn own_terminal(&self) -> Option<String> {
        match self {
            Target::Local => std::env::var(poimen_protocol::ENV_TERMINAL_ID)
                .ok()
                .filter(|id| !id.is_empty()),
            Target::Machine(_) => None,
        }
    }
}

/// The machine of `--machine`, checked: its server must answer with this protocol.
fn machine_target(name: &str) -> Result<Target, String> {
    let home = std::env::home_dir().filter(|h| !h.as_os_str().is_empty());
    let (machines, warnings) = remote::load(home.as_deref())?;
    for w in warnings {
        poimen_console::note!("poimen: config.json: {w}");
    }
    let machine = remote::find(&machines, name)?;
    remote::require(&machine)?;
    Ok(Target::Machine(Box::new(machine)))
}

/// `poimen machines`: no server is started and none is needed.
fn machines(json: bool) -> ExitCode {
    let home = std::env::home_dir().filter(|h| !h.as_os_str().is_empty());
    let (list, warnings) = match remote::load(home.as_deref()) {
        Ok(r) => r,
        Err(e) => {
            poimen_console::note!("poimen: {e}");
            return ExitCode::FAILURE;
        }
    };
    for w in warnings {
        poimen_console::note!("poimen: config.json: {w}");
    }
    match remote::list(&list, json, &mut std::io::stdout()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            poimen_console::note!("poimen: {e}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (machine, command) = match cli::parse_invocation(&args) {
        Ok(cli::Invocation { machine, command }) => (machine, Ok(command)),
        Err(e) => (None, Err(e)),
    };
    let target = match (&command, machine) {
        (Ok(Command::Help | Command::Version | Command::Machines { .. }), _) | (Err(_), _) => {
            Target::Local
        }
        (_, None) => Target::Local,
        (_, Some(name)) => match machine_target(&name) {
            Ok(t) => t,
            Err(e) => {
                poimen_console::note!("poimen: {e}");
                return ExitCode::FAILURE;
            }
        },
    };
    let local = matches!(target, Target::Local);
    match command {
        Ok(Command::Help) => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Ok(Command::Version) => {
            println!("poimen {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(Command::Machines { json }) => machines(json),
        // No server is needed: the app the link starts brings its own.
        Ok(Command::Open { link }) => open(&link),
        Ok(Command::Skills(c)) => match poimen_console::skills::run(
            &c,
            std::env::home_dir()
                .filter(|h| !h.as_os_str().is_empty())
                .as_deref(),
            &mut std::io::stdout(),
        ) {
            Ok(()) => ExitCode::SUCCESS,
            Err(poimen_console::skills::Error::Usage(m)) => {
                poimen_console::note!("poimen: {m}");
                ExitCode::from(2)
            }
            Err(poimen_console::skills::Error::Io(e)) => {
                poimen_console::note!("poimen: {e}");
                ExitCode::FAILURE
            }
        },
        Ok(cmd)
            if local
                && !matches!(
                    cmd,
                    Command::AgentLog(_)
                        | Command::Doctor { .. }
                        | Command::Integration(_)
                        | Command::SandboxSetup
                )
                && !start_server() =>
        {
            ExitCode::FAILURE
        }
        Ok(Command::Tui) => tui(&target),
        Ok(Command::Attach(a)) => attach(a, &target),
        Ok(Command::SessionRun(a)) => session_run(&a, &target),
        Ok(Command::Wait(a)) => ExitCode::from(poimen_console::wait::run(
            &target.client(),
            &a,
            &mut std::io::stdout(),
            &mut std::io::stderr(),
        )),
        Ok(Command::Mcp) => {
            let client = Client::new(poimen_protocol::terminal_socket_path());
            let terminal = std::env::var(poimen_protocol::ENV_TERMINAL_ID).ok();
            let stdin = std::io::BufReader::new(std::io::stdin());
            let env = poimen_console::mcp::Env {
                terminal_id: terminal.as_deref(),
                home: std::env::home_dir().filter(|h| !h.as_os_str().is_empty()),
                confirm_wait: poimen_console::mcp::CONFIRM_WAIT,
                events_dir: poimen_core::agent_events::shared_dir_here(),
            };
            match poimen_console::mcp::serve_with(&client, &env, stdin, &mut std::io::stdout()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    poimen_console::note!("poimen: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        Ok(Command::Integration(i)) => integration(&i),
        Ok(Command::Doctor { json, bundle }) => doctor(json, bundle.as_deref()),
        Ok(Command::SandboxSetup) => sandbox_setup(),
        Ok(Command::Limits { json }) => {
            let home = std::env::home_dir().filter(|h| !h.as_os_str().is_empty());
            let out = &mut std::io::stdout();
            match commands::limits(&target.client(), home.as_deref(), json, out) {
                Ok(()) => ExitCode::SUCCESS,
                Err(commands::Failure(m)) => {
                    poimen_console::note!("poimen: {m}");
                    ExitCode::FAILURE
                }
            }
        }
        Ok(Command::AgentLog(a)) => agent_log(&a),
        Ok(Command::Devices(c)) => devices(&c, &target),
        Ok(Command::Request(r)) => {
            let client = target.client();
            match commands::run(&client, &r, commands::PROMPT_WAIT, &mut std::io::stdout()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(commands::Failure(m)) => {
                    poimen_console::note!("poimen: {m}");
                    ExitCode::FAILURE
                }
            }
        }
        Err(e) => {
            poimen_console::note!("poimen: {e}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// `poimen agent-log`: reads files only, so no server is needed or started.
fn agent_log(args: &poimen_console::agent_log::AgentLogArgs) -> ExitCode {
    let state_file = poimen_protocol::files::state_file_path();
    let dir = state_file.parent().unwrap_or(std::path::Path::new("."));
    let now = poimen_protocol::files::now_secs();
    match poimen_console::agent_log::run(dir, args, now, &mut std::io::stdout().lock()) {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => {
            poimen_console::note!("poimen: {e}");
            ExitCode::FAILURE
        }
        _ => ExitCode::SUCCESS,
    }
}

/// `poimen open`: exit 3 when nothing took the link.
fn open(link: &str) -> ExitCode {
    match poimen_console::open::Opener::system().open(link) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            poimen_console::note!("poimen: {e}");
            ExitCode::from(3)
        }
    }
}

/// `poimen devices`: the answer to the question of `pair` comes from stdin.
fn devices(command: &cli::DevicesCommand, target: &Target) -> ExitCode {
    let home = std::env::home_dir().filter(|h| !h.as_os_str().is_empty());
    use std::io::IsTerminal;
    let terminal = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    let result = poimen_console::devices::run(
        &target.client(),
        home.as_deref(),
        command,
        terminal,
        &mut std::io::stdin().lock(),
        &mut std::io::stdout(),
    );
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(commands::Failure(m)) => {
            poimen_console::note!("poimen: {m}");
            ExitCode::FAILURE
        }
    }
}

/// Starts `poimen-server` when none runs (#1171); false after printing why it could not.
fn start_server() -> bool {
    match poimen_console::server_start::ensure_for_console() {
        Ok(()) => true,
        Err(e) => {
            poimen_console::note!("poimen: {e}");
            false
        }
    }
}

fn attach(a: cli::AttachArgs, target: &Target) -> ExitCode {
    let client = target.client();
    let stop = Arc::new(AtomicBool::new(false));
    // Raw mode turns Ctrl+C into a byte for the terminal; these arrive from outside (kill, a
    // closing window) and make the session end through its normal path, which restores the mode.
    #[cfg(unix)]
    for sig in [
        signal_hook::consts::SIGTERM,
        signal_hook::consts::SIGHUP,
        signal_hook::consts::SIGINT,
    ] {
        let _ = signal_hook::flag::register(sig, Arc::clone(&stop));
    }
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut stdin = std::io::stdin().lock();
        let mut buf = [0u8; 1024];
        while let Ok(n) = stdin.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                return;
            }
        }
    });
    let opts = Options {
        terminal_id: a.terminal_id,
        mode: a.mode,
        take_over: a.take_over,
        // `console.prefix` when it is a Ctrl+letter key (a byte), else the default Ctrl+B.
        prefix: tui::config::load(std::env::home_dir().as_deref())
            .prefix
            .ctrl_byte()
            .unwrap_or(poimen_console::keys::DEFAULT_PREFIX),
    };
    let mut tty = LocalTerminal;
    let result = {
        let guard = match RawGuard::new(&mut tty) {
            Ok(g) => g,
            Err(e) => {
                poimen_console::note!("poimen: this is not a terminal: {e}");
                return ExitCode::FAILURE;
            }
        };
        let size = || guard.size();
        let mut out = std::io::stdout();
        session::run(&client, &opts, rx, &mut out, &size, &stop)
    };
    let _ = std::io::stdout().flush();
    match result {
        Ok(Outcome::Detached) => {
            poimen_console::note!("[detached; the terminal keeps running]");
            ExitCode::SUCCESS
        }
        Ok(Outcome::Exited(code)) => {
            let with = code.map(|c| format!(" with {c}")).unwrap_or_default();
            poimen_console::note!("[terminal exited{with}]");
            ExitCode::SUCCESS
        }
        Ok(Outcome::ServerDetached(reason)) => {
            poimen_console::note!("[detached by the server: {reason:?}]");
            ExitCode::FAILURE
        }
        Ok(Outcome::Interrupted) => {
            poimen_console::note!("[interrupted]");
            ExitCode::FAILURE
        }
        Ok(Outcome::Closed(e)) => {
            poimen_console::note!("[connection ended: {e}]");
            ExitCode::FAILURE
        }
        Err(e) => {
            poimen_console::note!("poimen: {e}");
            ExitCode::FAILURE
        }
    }
}

/// The TUI on the local terminal, until detach, a signal or the server going away.
fn tui(target: &Target) -> ExitCode {
    let client = target.client();
    let home = std::env::home_dir().filter(|h| !h.as_os_str().is_empty());
    let opts = tui::Options {
        config: tui::config::load(home.as_deref()),
        home: home.map(|h| h.display().to_string()),
        own_terminal: target.own_terminal(),
        machine: matches!(target, Target::Machine(_)),
        mirror: None,
        issues: None,
        outer: Arc::new(Mutex::new(std::io::stdout())),
    };
    let stop = Arc::new(AtomicBool::new(false));
    // Raw mode turns Ctrl+C into a key for the terminal; these arrive from outside (kill, a
    // closing window) and end the TUI through its normal path, which restores the local terminal.
    #[cfg(unix)]
    for sig in [
        signal_hook::consts::SIGTERM,
        signal_hook::consts::SIGHUP,
        signal_hook::consts::SIGINT,
    ] {
        let _ = signal_hook::flag::register(sig, Arc::clone(&stop));
    }
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        while let Ok(ev) = crossterm::event::read() {
            if tx.send(ev).is_err() {
                return;
            }
        }
    });
    tui::screen::install_panic_hook();
    let mut screen = LocalScreen;
    let result = {
        let _guard = match ScreenGuard::new(&mut screen) {
            Ok(g) => g,
            Err(e) => {
                poimen_console::note!("poimen: this is not a terminal: {e}");
                return ExitCode::FAILURE;
            }
        };
        match ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(std::io::stdout())) {
            Ok(mut terminal) => tui::run(&client, &opts, rx, &mut terminal, &stop),
            Err(e) => Err(session::Error::Io(e)),
        }
    };
    match result {
        Ok(tui::Outcome::Detached) => {
            poimen_console::note!("[detached; the terminals keep running]");
            ExitCode::SUCCESS
        }
        Ok(tui::Outcome::Interrupted) => {
            poimen_console::note!("[interrupted; the terminals keep running]");
            ExitCode::FAILURE
        }
        Ok(tui::Outcome::ServerGone(e)) => {
            poimen_console::note!("[connection to poimen-server ended: {e}]");
            ExitCode::FAILURE
        }
        Err(e) => {
            poimen_console::note!("poimen: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `poimen integration`: the hooks call `poimen-server hook ...`, so the hook binary is the server
/// (`POIMEN_HOOK_EXE`, else next to the console, else on the login-shell `PATH`).
fn integration(i: &cli::Integration) -> ExitCode {
    let hook_exe = match std::env::var_os(poimen_protocol::ENV_HOOK_EXE).filter(|v| !v.is_empty()) {
        Some(given) => poimen_server::claude::hook_exe(Some(given), std::env::current_exe),
        None => {
            let bin_dir = std::env::current_exe()
                .ok()
                .and_then(|e| e.parent().map(std::path::Path::to_path_buf));
            poimen_console::server_start::find_server(
                bin_dir.as_deref(),
                &poimen_core::gui_path::child_path(),
            )
            .ok_or_else(|| {
                format!(
                    "{} was not found next to poimen or on PATH",
                    poimen_console::server_start::server_name()
                )
            })
        }
    };
    let mut args = vec![i.action.clone(), i.kind.clone()];
    if let Some(path) = &i.settings {
        args.extend(["--settings".to_owned(), path.clone()]);
    }
    poimen_server::integration::run(&args, "poimen", hook_exe)
}

/// `poimen sandbox setup`: no server is started and none is needed.
fn sandbox_setup() -> ExitCode {
    use poimen_core::sandbox_runtime::{self, Setup};
    let path = poimen_core::gui_path::child_path();
    let data_dir = sandbox_runtime::data_dir();
    let setup = Setup {
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        data_dir: data_dir.as_deref(),
        search_path: &path,
        release: env!("CARGO_PKG_VERSION"),
        fetch: &poimen_core::release_download::Curl,
        version_of: &|program| sandbox_runtime::run_version(program, &path),
    };
    match poimen_console::sandbox_setup::run(&setup, &mut std::io::stdout()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            poimen_console::note!("poimen: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `poimen doctor`: the report on stdout (text or JSON), optionally the bundle file.
fn doctor(json: bool, bundle: Option<&str>) -> ExitCode {
    use poimen_console::doctor::{self, collect};
    let client = Client::new(poimen_protocol::terminal_socket_path());
    let state_file = poimen_protocol::files::state_file_path();
    let path = poimen_core::gui_path::child_path();
    let home = std::env::home_dir().filter(|h| !h.as_os_str().is_empty());
    let hosts = poimen_protocol::terminal_socket_path()
        .parent()
        .map(|d| d.join("hosts"))
        .unwrap_or_default();
    let env = collect::Env {
        client: &client,
        state_file: state_file.clone(),
        hosts: hosts.clone(),
        bin_dir: std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(std::path::Path::to_path_buf)),
        console: std::env::current_exe().ok(),
        path: path.clone(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS,
        data_dir: poimen_core::sandbox_runtime::data_dir(),
        system: doctor::wsl::System {
            read: &|p| std::fs::read_to_string(p).ok(),
            var: &|name| std::env::var(name).ok(),
            sandbox_off: poimen_core::sandbox_profile::settings_of_home(home.as_deref()).profile
                == poimen_core::sandbox_profile::Profile::None,
        },
    };
    let runner = collect::SystemRunner {
        path,
        timeout: collect::PROBE_TIMEOUT,
    };
    let inputs = collect::collect(&env, &runner);
    let report = doctor::report(&inputs, true);
    if json {
        println!("{}", report.to_json());
    } else {
        print!("{}", report.to_text());
    }
    if let Some(out) = bundle {
        let home = std::env::home_dir();
        let value = doctor::bundle::build(&inputs, &state_file, &hosts, home.as_deref());
        match doctor::bundle::write(std::path::Path::new(out), &value) {
            // On stderr, so `--json` stays one document.
            Ok(()) => {
                poimen_console::note!("wrote the diagnostics bundle to {out}; nothing was uploaded")
            }
            Err(e) => {
                poimen_console::note!("poimen: {e}");
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::from(report.exit_code())
}

/// `poimen session run`: records on stdout, diagnostics on stderr, the exit code of the outcome.
fn session_run(a: &cli::SessionRunArgs, target: &Target) -> ExitCode {
    use poimen_console::session_run::{self as run, Env, Signals};
    let client = target.client();
    let signals = Signals::default();
    // The wait ends and the terminal keeps running (unless `--close-on-end`).
    #[cfg(unix)]
    {
        let _ = signal_hook::flag::register(signal_hook::consts::SIGINT, Arc::clone(&signals.int));
        let _ =
            signal_hook::flag::register(signal_hook::consts::SIGTERM, Arc::clone(&signals.term));
    }
    let env = Env {
        caller: target.own_terminal(),
        home: std::env::home_dir().filter(|h| !h.as_os_str().is_empty()),
        confirm_wait: poimen_client::agent::CONFIRM_WAIT,
    };
    let code = run::run(
        &client,
        &env,
        a,
        &signals,
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    );
    ExitCode::from(code)
}
