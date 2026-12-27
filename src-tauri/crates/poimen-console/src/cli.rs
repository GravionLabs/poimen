//! Arguments of `poimen`: none for the TUI, else a command.

use poimen_protocol::{AttachMode, Placement, SplitDirection};

mod agent_log;
mod devices;
mod integration;
mod layout;
mod open;
mod skills;
mod terminal;
pub use devices::DevicesCommand;
pub use integration::Integration;
pub use layout::TrustFlag;
pub use skills::SkillsCommand;
pub use terminal::WaitArgs;

/// A raw string: a `\` line continuation would drop the indentation of the next line.
pub const USAGE: &str = r#"usage: poimen [<command>]

  (none)                              the TUI: spaces and terminals, the selected one attached.
                                      Ctrl+B then: d detaches, : palette, N notifications,
                                      c new tab, % " split, h j k l focus, Up/Down select,
                                      b sidebar (console.prefix, console.keys)
  ls [--json]                         spaces, terminals and agent status
  status <terminal> [--json]          one terminal: state and agent status
  new <space> [--name <n>] [-- cmd..] a new terminal in a space (id or name); prints its id
  space new <dir> [--name <n>] [--trust|--without-commands]
                                      a new space (layout of the project); prints its id. A project
                                      file with untrusted commands: exit 1 listing them and the
                                      hash, unless --trust runs them or --without-commands skips
  space rename <space> <name>         renames a space (id or name)
  space close <space> [--yes]         closes a space and its terminals; --yes when an agent runs
  tab new <space> [--name <n>] [-- cmd..]
                                      a new tab (id or name of the space); prints the tab id
  tab rename <tab> <name>             renames a tab (id or name)
  tab close <tab> [--yes]             closes a tab and its terminals; --yes when an agent runs
  tab split <terminal> right|down [--ratio <r>] [-- cmd..]
                                      splits the terminal's pane; prints the new terminal id
  tab focus <tab> [<terminal>]        focuses a tab (and a terminal in it) for every client
  send <terminal> [--enter] <text..>  types the text as it is (--enter adds Enter)
  prompt <terminal> <text..>          prompts the agent; refused while it is working or blocked
  wait <terminal>.. [--timeout <s>] [--json]
                                      waits for the first of the terminals to be done, error,
                                      blocked or gone and prints which. Exit: 0 done, 1 failure,
                                      2 usage, 4 error, 5 connection lost, 7 blocked, 8 gone,
                                      9 timeout
  read <terminal> [--lines <n>] [--agent] [--json]
                                      the screen text of the terminal (the last 50 lines, at most
                                      500), or with --agent the last message of its agent
  close <terminal> [--yes]            closes one terminal; --yes when an agent runs
  session run --harness <id> --prompt <text> [--model <m>] [--cwd <dir>] [--space <id>]
              [--run <id>] [--task <id>] [--env KEY=VALUE].. [--name <n>]
              [--placement editor|panel] [--close-on-end]
                                      runs one agent session in a new terminal and waits for its
                                      end (ADR 0016). Prints one JSON object per line on stdout:
                                      {"type":"started","terminal":..,"space":..}, {"type":"status",
                                      "status":"working|blocked|done|error|gone"} per change and
                                      {"type":"ended","status":"done|error|gone","terminal":..}
                                      last. --space defaults to the space of POIMEN_TERMINAL_ID.
                                      SIGINT/SIGTERM end the wait and leave the terminal running;
                                      --close-on-end ends the agent (its exitInput) and closes the
                                      terminal instead. Exit: 0 done, 2 usage, 3 start failed,
                                      4 error or gone, 5 connection lost, 6 permission refused,
                                      130 SIGINT, 143 SIGTERM
  machines [--json]                   the machines of config.json and whether their server answers
  agent-log [--since <time|duration>] [--caller <terminal>] [--space <id|name>] [--json]
                                      what agents wrote through mcp and who or what allowed it,
                                      with confirmations and grants (agents.log of this machine).
                                      --since: 30s, 15m, 2h, 7d, 2026-12-27 or
                                      2026-12-27T13:05:00Z (UTC); --json: the lines as they are
  devices pair [--relay <url>]        pairs a phone: prints a QR code, waits for the phone and asks
                                      y/N with its check code. --relay defaults to `relay.url`
  devices list [--json]               the paired phones
  devices revoke <id|name>            unpairs a phone and ends its connections
  devices approvals <id|name> on|off  whether a phone may approve permission requests
  limits [--json]                     the usage of the agent accounts and whether starts are gated;
                                      exit 0 also when gated
  open <owner/name>#<n> [--pr <n>] | <link>
                                      opens the dialog of an item (issue <n>, its pull request) in
                                      the app of this computer, as a poimen:// link does. Exit: 0 the
                                      system took the link, 2 refused link, 3 no app to open it
  mcp                                 a stdio MCP server for agents: read tools, start_agent,
                                      prompt_agent, wait_agent, report_done
  integration install|uninstall|status claude|copilot|gemini|codex|opencode [--settings <path>]
                                      the agent's status hooks and its `poimen mcp` entry
  doctor [--json] [--bundle <file>]   checks console, server, PTY host, state, agent hooks, tools,
                                      sandbox dependencies;
                                      --bundle writes a local diagnostics file (never uploaded)
  sandbox setup                       makes `srt`, the engine of the agent sandbox, available:
                                      uses the pinned version when found, else downloads it
  skills list [--json]                the agent guides compiled into this binary
  skills get <topic> [--reference <name>] [--full] [--json]
                                      prints a guide (its references are named in it); --full adds
                                      all references. Unknown topic or reference: exit 2 with a list
  skills install|uninstall [--agent <id>] [--dry-run] [--json]
                                      guide stubs in the skill directory of an agent
  -V, --version                       prints the version
  attach [--control [--takeover]] <terminal>
                                      shows a terminal; observes by default, --control sends your
                                      input and sets the size, --takeover replaces a controller.
                                      Detach with Ctrl+B d (Ctrl+B Ctrl+B sends Ctrl+B)

--machine <name> before any command (or alone, for the TUI) uses the poimen-server of a machine
of config.json (`machines`) over ssh instead of the local one. mcp, doctor, limits, agent-log, devices, sandbox, open and integration stay local.
Inside a poimen terminal the server comes from POIMEN_SOCKET, else the default socket.
Guide: https://gravionlabs.github.io/poimen/guide/console"#;

#[derive(Debug, PartialEq, Eq)]
pub struct AttachArgs {
    pub terminal_id: String,
    pub mode: AttachMode,
    pub take_over: bool,
}

/// The arguments of `poimen session run` (#1257).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SessionRunArgs {
    pub harness: String,
    pub prompt: String,
    pub model: Option<String>,
    pub cwd: Option<String>,
    pub space: Option<String>,
    pub run: Option<String>,
    pub task: Option<String>,
    pub env: Vec<(String, String)>,
    pub name: Option<String>,
    pub placement: Option<Placement>,
    pub close_on_end: bool,
}

/// The commands that talk to the server in single requests (everything but `attach`).
#[derive(Debug, PartialEq)]
pub enum Request {
    Ls {
        json: bool,
    },
    Status {
        terminal: String,
        json: bool,
    },
    New {
        space: String,
        name: Option<String>,
        command: Option<Vec<String>>,
    },
    Send {
        terminal: String,
        text: String,
        enter: bool,
    },
    Prompt {
        terminal: String,
        text: String,
    },
    /// `space new <dir> [--name n] [--trust|--without-commands]` (#1172).
    SpaceNew {
        dir: String,
        name: Option<String>,
        trust: Option<TrustFlag>,
    },
    SpaceRename {
        space: String,
        name: String,
    },
    SpaceClose {
        space: String,
        yes: bool,
    },
    TabNew {
        space: String,
        name: Option<String>,
        command: Option<Vec<String>>,
    },
    TabRename {
        tab: String,
        name: String,
    },
    TabClose {
        tab: String,
        yes: bool,
    },
    TabSplit {
        terminal: String,
        direction: SplitDirection,
        ratio: Option<f64>,
        command: Option<Vec<String>>,
    },
    TabFocus {
        tab: String,
        terminal: Option<String>,
    },
    /// `read <terminal> [--lines n] [--agent]`: the screen text, or the agent's last message.
    Read {
        terminal: String,
        lines: Option<usize>,
        agent: bool,
        json: bool,
    },
    Close {
        terminal: String,
        yes: bool,
    },
}

#[derive(Debug, PartialEq)]
pub enum Command {
    Attach(AttachArgs),
    Request(Request),
    /// `poimen wait`: its exit code names the outcome.
    Wait(WaitArgs),
    /// A stdio MCP server (ADR 0012).
    Mcp,
    /// `poimen session run` (#1257, ADR 0016).
    SessionRun(SessionRunArgs),
    /// `poimen machines [--json]` (#1176).
    Machines {
        json: bool,
    },
    /// `poimen agent-log` (#2524).
    AgentLog(crate::agent_log::AgentLogArgs),
    /// `poimen devices pair|list|revoke|approvals`.
    Devices(DevicesCommand),
    /// `poimen limits [--json]` (#1513).
    Limits {
        json: bool,
    },
    /// `poimen doctor` (#972).
    Doctor {
        json: bool,
        bundle: Option<String>,
    },
    /// `poimen sandbox setup` (ADR 0044).
    SandboxSetup,
    /// `poimen open`: the checked `poimen://` link for the app.
    Open {
        link: String,
    },
    /// `poimen integration install|uninstall|status <kind> [--settings <path>]` (#1173).
    Integration(Integration),
    /// `poimen skills list|get|install|uninstall` (#1344, #1345): guides compiled into the binary.
    Skills(SkillsCommand),
    /// No arguments: the TUI.
    Tui,
    Help,
    Version,
}

/// The arguments with the global `--machine <name>` (#1176) taken off the front.
#[derive(Debug, PartialEq)]
pub struct Invocation {
    pub machine: Option<String>,
    pub command: Command,
}

/// [`parse`] after a leading `--machine <name>` or `--machine=<name>`. A command that only acts
/// on this machine is a usage error with a machine.
pub fn parse_invocation(args: &[String]) -> Result<Invocation, String> {
    let (machine, rest) = match args.split_first() {
        Some((first, rest)) if first == "--machine" => match rest.split_first() {
            Some((name, rest)) if !name.is_empty() && !name.starts_with('-') => {
                (Some(name.clone()), rest)
            }
            _ => return Err("--machine needs a machine name".into()),
        },
        Some((first, rest)) if first.starts_with("--machine=") => {
            let name = &first["--machine=".len()..];
            if name.is_empty() {
                return Err("--machine needs a machine name".into());
            }
            (Some(name.to_owned()), rest)
        }
        _ => (None, args),
    };
    let command = parse(rest)?;
    if machine.is_some() {
        match command {
            Command::Mcp => return Err("`poimen mcp` always uses the local server".into()),
            Command::Doctor { .. } => {
                return Err("`poimen doctor` checks this machine only".into());
            }
            Command::Limits { .. } => {
                return Err("`poimen limits` reads this machine only".into());
            }
            Command::AgentLog(_) => {
                return Err("`poimen agent-log` reads this machine only".into());
            }
            Command::Devices(_) => {
                return Err(
                    "`poimen devices` manages the phones of this machine; it takes no --machine"
                        .into(),
                );
            }
            Command::Integration(_) => {
                return Err(
                    "`poimen integration` changes this machine only; run it on the machine".into(),
                );
            }
            Command::SandboxSetup => {
                return Err("`poimen sandbox setup` installs on this machine only".into());
            }
            Command::Open { .. } => {
                return Err(
                    "`poimen open` shows the item on this computer; it takes no --machine".into(),
                );
            }
            Command::Skills(_) => {
                return Err(
                    "`poimen skills` prints guides of this binary; it takes no --machine".into(),
                );
            }
            Command::Machines { .. } => {
                return Err("`poimen machines` lists the machines; it takes no --machine".into());
            }
            Command::Request(Request::SpaceNew { ref dir, .. })
                if !crate::space_tab::is_absolute_anywhere(dir) =>
            {
                return Err(format!(
                    "`poimen --machine space new` needs an absolute path on the machine, \
                     not `{dir}`"
                ));
            }
            _ => {}
        }
    }
    Ok(Invocation { machine, command })
}

/// Parses the arguments after the program name. `Err` is a usage message (exit code 2).
pub fn parse(args: &[String]) -> Result<Command, String> {
    let Some((name, rest)) = args.split_first() else {
        return Ok(Command::Tui);
    };
    if wants_help(name, rest) {
        return Ok(Command::Help);
    }
    match name.as_str() {
        "-h" | "--help" | "help" => Ok(Command::Help),
        "-V" | "--version" => Ok(Command::Version),
        "attach" => parse_attach(rest),
        "session" => parse_session(rest),
        "space" => layout::parse_space(rest),
        "tab" => layout::parse_tab(rest),
        "mcp" => no_more(rest, 0).map(|()| Command::Mcp),
        "doctor" => parse_doctor(rest),
        "sandbox" => parse_sandbox(rest),
        "skills" => skills::parse(rest),
        "open" => open::parse(rest),
        "machines" => {
            let (json, pos) = switch(rest, "--json")?;
            no_more(&pos, 0)?;
            Ok(Command::Machines { json })
        }
        "agent-log" => agent_log::parse(rest),
        "devices" => devices::parse(rest),
        "integration" => integration::parse(rest),
        "limits" => {
            let (json, pos) = switch(rest, "--json")?;
            no_more(&pos, 0)?;
            Ok(Command::Limits { json })
        }
        "ls" => {
            let (json, pos) = switch(rest, "--json")?;
            no_more(&pos, 0)?;
            Ok(Command::Request(Request::Ls { json }))
        }
        "status" => {
            let (json, pos) = switch(rest, "--json")?;
            let [terminal] = exactly(pos, "terminal id")?;
            Ok(Command::Request(Request::Status { terminal, json }))
        }
        "new" => parse_new(rest),
        "wait" => terminal::parse_wait(rest),
        "read" => terminal::parse_read(rest),
        "close" => terminal::parse_close(rest),
        "send" => {
            let (opts, tail) = split_dashdash(rest);
            let (enter, mut pos) = switch(opts, "--enter")?;
            pos.extend(tail.iter().cloned());
            let (terminal, text) = terminal_and_text(pos)?;
            Ok(Command::Request(Request::Send {
                terminal,
                text,
                enter,
            }))
        }
        "prompt" => {
            let (opts, tail) = split_dashdash(rest);
            let mut pos = opts.to_vec();
            pos.extend(tail.iter().cloned());
            let (terminal, text) = terminal_and_text(pos)?;
            Ok(Command::Request(Request::Prompt { terminal, text }))
        }
        other => Err(format!("unknown command `{other}`")),
    }
}

/// `-h`/`--help` asks for help only where it is an option: never after `--`, and for `send` and
/// `prompt` (free text) only before the first positional argument.
fn wants_help(name: &str, rest: &[String]) -> bool {
    let free_text = matches!(name, "send" | "prompt");
    let mut value_next = false;
    for a in rest {
        // The value of a `session run` option (a prompt) may be `--help`.
        if std::mem::take(&mut value_next) {
            continue;
        }
        if name == "session" && SESSION_VALUE_OPTIONS.contains(&a.as_str()) {
            value_next = true;
            continue;
        }
        if a == "--" {
            return false;
        }
        if a == "-h" || a == "--help" {
            return true;
        }
        if free_text && !a.starts_with('-') {
            return false;
        }
    }
    false
}

/// Splits at the first `--`: the options part and the words after it (taken as they are).
fn split_dashdash(args: &[String]) -> (&[String], &[String]) {
    match args.iter().position(|a| a == "--") {
        Some(i) => (&args[..i], &args[i + 1..]),
        None => (args, &[]),
    }
}

/// Splits the switch `flag` from the words; any other `--option` is an error.
fn switch(args: &[String], flag: &str) -> Result<(bool, Vec<String>), String> {
    let mut on = false;
    let mut words = Vec::new();
    for a in args {
        if a == flag {
            on = true;
        } else if a.starts_with("--") {
            return Err(format!("unknown option `{a}`"));
        } else {
            words.push(a.clone());
        }
    }
    Ok((on, words))
}

fn no_more(words: &[String], max: usize) -> Result<(), String> {
    if words.len() > max {
        return Err(format!("unexpected argument `{}`", words[max]));
    }
    Ok(())
}

fn exactly<const N: usize>(words: Vec<String>, what: &str) -> Result<[String; N], String> {
    let n = words.len();
    words.try_into().map_err(|_| {
        if n < N {
            format!("missing {what}")
        } else {
            "too many arguments".to_string()
        }
    })
}

fn terminal_and_text(words: Vec<String>) -> Result<(String, String), String> {
    let mut it = words.into_iter();
    let terminal = it.next().ok_or("missing terminal id")?;
    let text = it.collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return Err("missing text".into());
    }
    Ok((terminal, text))
}

fn parse_new(args: &[String]) -> Result<Command, String> {
    let (own, command) = match args.iter().position(|a| a == "--") {
        Some(i) => (&args[..i], Some(args[i + 1..].to_vec())),
        None => (args, None),
    };
    if command.as_ref().is_some_and(Vec::is_empty) {
        return Err("missing command after `--`".into());
    }
    let (mut space, mut name) = (None, None);
    let mut it = own.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--name" => name = Some(it.next().ok_or("--name needs a value")?.clone()),
            flag if flag.starts_with('-') => return Err(format!("unknown option `{flag}`")),
            word if space.is_none() => space = Some(word.to_string()),
            _ => return Err("only one space can be given".into()),
        }
    }
    Ok(Command::Request(Request::New {
        space: space.ok_or("missing space")?,
        name,
        command,
    }))
}

const SESSION_VALUE_OPTIONS: [&str; 9] = [
    "--harness",
    "--model",
    "--prompt",
    "--cwd",
    "--space",
    "--run",
    "--task",
    "--env",
    "--name",
];

fn parse_session(args: &[String]) -> Result<Command, String> {
    match args.split_first() {
        Some((sub, rest)) if sub == "run" => parse_session_run(rest),
        Some((sub, _)) => Err(format!("unknown session command `{sub}`")),
        None => Err("missing session command (run)".into()),
    }
}

fn parse_session_run(args: &[String]) -> Result<Command, String> {
    let mut a = SessionRunArgs::default();
    let (mut harness, mut prompt) = (None, None);
    let mut it = args.iter();
    while let Some(opt) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{opt} needs a value"))
        };
        match opt.as_str() {
            "--harness" => harness = Some(value()?),
            "--prompt" => prompt = Some(value()?),
            "--model" => a.model = Some(value()?),
            "--cwd" => a.cwd = Some(value()?),
            "--space" => a.space = Some(value()?),
            "--run" => a.run = Some(value()?),
            "--task" => a.task = Some(value()?),
            "--name" => a.name = Some(value()?),
            "--env" => {
                let kv = value()?;
                match kv.split_once('=') {
                    Some((k, v)) if !k.is_empty() => a.env.push((k.to_string(), v.to_string())),
                    _ => return Err(format!("--env needs KEY=VALUE, got `{kv}`")),
                }
            }
            "--placement" => {
                a.placement = Some(match value()?.as_str() {
                    "editor" => Placement::Editor,
                    "panel" => Placement::Panel,
                    other => return Err(format!("--placement is editor or panel, got `{other}`")),
                });
            }
            "--close-on-end" => a.close_on_end = true,
            flag if flag.starts_with('-') => return Err(format!("unknown option `{flag}`")),
            word => return Err(format!("unexpected argument `{word}`")),
        }
    }
    a.harness = harness
        .filter(|h| !h.is_empty())
        .ok_or("missing --harness")?;
    a.prompt = prompt.ok_or("missing --prompt")?;
    Ok(Command::SessionRun(a))
}

fn parse_doctor(args: &[String]) -> Result<Command, String> {
    let (mut json, mut bundle) = (false, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => json = true,
            "--bundle" => bundle = Some(it.next().ok_or("--bundle needs a file")?.clone()),
            other if other.starts_with('-') => return Err(format!("unknown option `{other}`")),
            other => return Err(format!("unexpected argument `{other}`")),
        }
    }
    Ok(Command::Doctor { json, bundle })
}

fn parse_sandbox(args: &[String]) -> Result<Command, String> {
    match args.split_first() {
        Some((sub, rest)) if sub == "setup" => no_more(rest, 0).map(|()| Command::SandboxSetup),
        Some((sub, _)) => Err(format!("unknown sandbox command `{sub}`")),
        None => Err("missing sandbox command (setup)".into()),
    }
}

fn parse_attach(args: &[String]) -> Result<Command, String> {
    let (mut control, mut take_over, mut terminal) = (false, false, None);
    for a in args {
        match a.as_str() {
            "--control" => control = true,
            "--takeover" => take_over = true,
            flag if flag.starts_with('-') => return Err(format!("unknown option `{flag}`")),
            id if terminal.is_none() => terminal = Some(id.to_string()),
            _ => return Err("only one terminal can be attached".into()),
        }
    }
    let terminal_id = terminal.ok_or("missing terminal id")?;
    if take_over && !control {
        return Err("--takeover needs --control".into());
    }
    Ok(Command::Attach(AttachArgs {
        terminal_id,
        mode: if control {
            AttachMode::Control
        } else {
            AttachMode::Observe
        },
        take_over,
    }))
}

#[cfg(test)]
mod tests;
