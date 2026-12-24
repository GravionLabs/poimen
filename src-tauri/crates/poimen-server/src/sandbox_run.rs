//! `poimen-server sandbox-run`: an agent started in a terminal under a sandbox profile
//! (ADR 0044). The client types it in front of the agent's command; it tells the server, wraps
//! the command with the sandbox engine and waits for its end. It never runs the command
//! unsandboxed instead.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitStatus;

use poimen_client::Client;
use poimen_core::agent_events::shared_dir_here;
use poimen_core::sandbox_profile::{ENV_SANDBOXED, Profile, settings_of_home};
use poimen_protocol::ENV_SOCKET;
use poimen_protocol::sandbox::{SandboxSocket, TerminalReportSandbox};
use poimen_server::sandbox::{self, DenialSpec, SandboxStart, SrtEngine};

/// The exit code of a command that was not started.
const NOT_STARTED: u8 = 126;

#[derive(Debug, PartialEq, Eq)]
struct Args {
    profile: Profile,
    harness: String,
    hosts: Vec<String>,
    /// The directory to write, when the server decided it.
    root: Option<PathBuf>,
    argv: Vec<String>,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let split = args
        .iter()
        .position(|a| a == "--")
        .ok_or("`--` is missing")?;
    let (mut profile, mut harness, mut hosts) = (None, String::new(), Vec::new());
    let mut root = None;
    for arg in &args[..split] {
        if let Some(name) = arg.strip_prefix("--profile=") {
            profile = Some(Profile::parse(name).ok_or_else(|| format!("unknown profile {name}"))?);
        } else if let Some(name) = arg.strip_prefix("--harness=") {
            harness = name.to_owned();
        } else if let Some(host) = arg.strip_prefix("--allow-host=") {
            hosts.push(host.to_owned());
        } else if let Some(dir) = arg.strip_prefix("--root=") {
            root = Some(PathBuf::from(dir));
        } else {
            return Err(format!("unknown argument {arg}"));
        }
    }
    let argv = args[split + 1..].to_vec();
    if argv.is_empty() {
        return Err("the command is missing".into());
    }
    Ok(Args {
        profile: profile.ok_or("--profile is missing")?,
        harness,
        hosts,
        root,
        argv,
    })
}

pub fn run(args: &[String]) -> u8 {
    match start(args) {
        Ok(code) => code,
        Err(reason) => {
            eprintln!("poimen: not started: {reason}");
            NOT_STARTED
        }
    }
}

fn start(args: &[String]) -> Result<u8, String> {
    let args = parse(args)?;
    // Sandboxes do not nest: the outer one already holds this process.
    if std::env::var_os(ENV_SANDBOXED).is_some() {
        return wait(&args.argv, &BTreeMap::new(), false);
    }
    let failed = |reason: String| format!("sandbox profile {}: {reason}", args.profile.name());
    if args.profile == Profile::None {
        return wait(&args.argv, &BTreeMap::new(), false);
    }
    let terminal = std::env::var(poimen_protocol::ENV_TERMINAL_ID).ok();
    let socket = poimen_protocol::terminal_socket_path();
    let cwd = std::env::current_dir().map_err(|e| failed(e.to_string()))?;
    let root = args.root.clone();
    let root = root.unwrap_or_else(|| sandbox::root_of(&cwd));
    let report = |profile: Option<Profile>| -> Result<Option<PathBuf>, String> {
        let Some(terminal_id) = terminal.clone() else {
            return Ok(None);
        };
        let params = TerminalReportSandbox {
            terminal_id,
            profile: profile.map(|p| p.name().to_owned()),
            root: profile.map(|_| root.clone()),
            harness: profile.map(|_| args.harness.clone()),
        };
        let params = serde_json::to_value(params).map_err(|e| e.to_string())?;
        let answer = Client::new(socket.clone())
            .request("terminal.report_sandbox", params)
            .map_err(|e| e.to_string())?;
        let answer: SandboxSocket = serde_json::from_value(answer).map_err(|e| e.to_string())?;
        if profile.is_some() && answer.socket.is_none() {
            return Err("it is of an older version".into());
        }
        Ok(answer.socket)
    };
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    // Of this machine's user, where the secrets are resolved; the typed line carries none.
    let secrets = settings_of_home(home.as_deref().map(std::path::Path::new)).secrets;
    let settings = poimen_server::state_file_path().with_file_name("sandbox");
    let id = format!("sandbox-run-{}", std::process::id());
    let denials = settings.join(format!("{id}.denials"));
    let engine = SrtEngine::system(home.map(PathBuf::from), settings);
    let events = std::env::var_os("AGENT_EVENTS_DIR").map(PathBuf::from);
    let events = events.or_else(shared_dir_here);
    // The run lock of `agent-scripts`.
    let locks = agent_scripts::dir::state_dir().map(|dir| dir.join("locks"));
    // First, and never without: the process gets this socket instead of the server's own.
    let own_socket = report(Some(args.profile))
        .map_err(|e| failed(format!("poimen-server cannot record it (restart it): {e}")))?;
    let _ended = Ended(|| drop(report(None)));
    let wrapped = sandbox::wrap(
        &engine,
        &SandboxStart {
            profile: args.profile,
            id: &id,
            argv: &args.argv,
            cwd: &cwd,
            env: &BTreeMap::new(),
            harness: &args.harness,
            root: Some(&root),
            socket: own_socket.as_deref(),
            server_dir: socket.parent().filter(|dir| dir.is_dir()),
            events_dir: events.as_deref(),
            write: locks.as_slice(),
            hosts: &args.hosts,
            secrets: &secrets,
            denials: Some(&denials),
        },
    )
    .map_err(failed)?;
    for secret in secrets.iter().filter(|s| !wrapped.secrets.contains(s)) {
        eprintln!(
            "poimen: secret {} not given: none of its hosts is reached in sandbox profile {}",
            secret.reference,
            args.profile.name()
        );
    }
    // Read here, outside the sandbox; the values go to the engine's process only.
    let path = std::env::var("PATH").unwrap_or_else(|_| poimen_core::gui_path::child_path());
    // The detection that hides interop inside the sandbox.
    let wsl = engine.windows.var.is_some();
    let mut env = match sandbox::secrets::environment(&wrapped, &path, wsl) {
        Ok(env) => env,
        Err(reason) => {
            for file in &wrapped.files {
                let _ = std::fs::remove_file(file);
            }
            return Err(failed(reason));
        }
    };
    // The hosts it is refused become a run of the terminal (#2165).
    let spec = DenialSpec {
        profile: args.profile.name().to_owned(),
        cwd: cwd.clone(),
        title: args.harness.clone(),
        events_dir: events.clone(),
        file: denials.clone(),
        read: 0,
        added: wrapped.added.clone(),
    };
    let follower = sandbox::follow(
        spec,
        terminal.as_deref().unwrap_or_default(),
        &wrapped.removed,
    );
    let own_socket = own_socket.unwrap_or_default();
    env.insert(ENV_SOCKET.to_owned(), own_socket.display().to_string());
    let code = wait(&wrapped.argv, &env, true).map_err(failed);
    drop(env);
    drop(follower);
    for file in &wrapped.files {
        let _ = std::fs::remove_file(file);
    }
    code
}

/// Runs at the end, whatever it was.
struct Ended<F: Fn()>(F);

impl<F: Fn()> Drop for Ended<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

/// Runs `argv` in this terminal and waits; signals of the terminal reach it, not only us.
fn wait(argv: &[String], env: &BTreeMap<String, String>, mark: bool) -> Result<u8, String> {
    ignore_signals().map_err(|e| e.to_string())?;
    let (program, rest) = argv.split_first().ok_or("the command is missing")?;
    let mut command = poimen_core::gui_path::command(program);
    command.args(rest).envs(env);
    if mark {
        command.env(ENV_SANDBOXED, "1");
    }
    let status = command.status().map_err(|e| format!("{program}: {e}"))?;
    Ok(exit_code(status))
}

/// A handled signal keeps us alive to clean up; the child starts with the default again.
#[cfg(unix)]
fn ignore_signals() -> std::io::Result<()> {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM};
    let seen = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    for signal in [SIGINT, SIGTERM, SIGHUP, SIGQUIT] {
        signal_hook::flag::register(signal, seen.clone())?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn ignore_signals() -> std::io::Result<()> {
    Ok(())
}

fn exit_code(status: ExitStatus) -> u8 {
    #[cfg(unix)]
    if let Some(signal) = std::os::unix::process::ExitStatusExt::signal(&status) {
        return 128u8.saturating_add(u8::try_from(signal).unwrap_or(0));
    }
    status.code().map_or(1, |c| u8::try_from(c).unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn the_arguments_of_a_typed_line_are_read() {
        let line = poimen_core::sandbox_profile::line_prefix(
            Profile::Worktree,
            "claude",
            &["a.example.com".into()],
        );
        let typed: Vec<String> = line.split_whitespace().skip(2).map(str::to_owned).collect();
        let parsed = parse(&[typed, args(&["claude", "--", "x"])].concat()).unwrap();
        assert_eq!(
            parsed,
            Args {
                profile: Profile::Worktree,
                harness: "claude".into(),
                hosts: args(&["a.example.com"]),
                root: None,
                argv: args(&["claude", "--", "x"]),
            }
        );
    }

    #[test]
    fn a_bad_line_starts_nothing() {
        for bad in [
            args(&["claude"]),
            args(&["--profile=strict", "--", "claude"]),
            args(&["--profile=worktree", "--"]),
            args(&["--harness=claude", "--", "claude"]),
        ] {
            assert_eq!(run(&bad), NOT_STARTED, "{bad:?}");
        }
    }
}
