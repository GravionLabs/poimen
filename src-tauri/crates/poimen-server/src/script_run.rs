//! `poimen-server script-run`: a gh-aw workflow run on an issue or a pull request, or of a
//! workflow with `safe-outputs` (ADR 0038). The `agent-scripts` binary has no way to take the
//! event of a run or an MCP server, its library has; the app starts this in a pane where it starts
//! the runner otherwise. Output and exit codes are the runner's (ADR 0019). The safe outputs of
//! the run go to the MCP server `poimen-server safe-outputs` (#1889). The scheduler starts it with
//! `--triggered` for a workflow with `safe-outputs` (#2200) and for an event of GitHub (#2193):
//! the limits of a triggered run, and the safe-output server for a workflow with `safe-outputs`.

use std::collections::BTreeMap;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use agent_scripts::expand::{Event, EventKind};
use agent_scripts::format::{Kind, Script};
use agent_scripts::harness::{self, Harness};
use agent_scripts::run::{Host, Outcome, Request, Status};
use poimen_protocol::{SafeOutputDeclared, SafeOutputRun, ScriptEvent, ScriptEventKind};
use poimen_server::safe_outputs;

const INVALID: u8 = 2;
const FAILED: u8 = 3;

struct Args {
    request: Request,
    event_file: Option<PathBuf>,
    /// The run id the app chose; needed for a workflow with `safe-outputs`.
    run: Option<String>,
}

/// The arguments the app builds (`scripts_run.rs`): the file, then only the joined `--x=` forms.
fn parse(args: &[String]) -> Result<Args, String> {
    let (script, rest) = args.split_first().ok_or("the script file is missing")?;
    let (mut hash, mut dir, mut event_file, mut run) = (None, None, None, None);
    let mut inputs = BTreeMap::new();
    let mut triggered = false;
    for arg in rest {
        if arg == "--triggered" {
            triggered = true;
        } else if let Some(value) = arg.strip_prefix("--expect-sha256=") {
            hash = Some(value.to_owned());
        } else if let Some(value) = arg.strip_prefix("--dir=") {
            dir = Some(PathBuf::from(value));
        } else if let Some(value) = arg.strip_prefix("--event-file=") {
            event_file = Some(PathBuf::from(value));
        } else if let Some(value) = arg.strip_prefix("--run=") {
            run = Some(value.to_owned());
        } else if let Some((key, value)) =
            arg.strip_prefix("--input=").and_then(|v| v.split_once('='))
        {
            inputs.insert(key.to_owned(), value.to_owned());
        } else {
            return Err(format!("unknown argument {arg}"));
        }
    }
    Ok(Args {
        request: Request {
            script: script.clone(),
            dir: dir.ok_or("--dir is missing")?,
            inputs,
            expect_sha256: Some(hash.ok_or("--expect-sha256 is missing")?),
            triggered,
            ..Request::default()
        },
        event_file,
        run,
    })
}

fn event(file: ScriptEvent) -> Event {
    Event {
        kind: match file.kind {
            ScriptEventKind::Issue => EventKind::Issue,
            ScriptEventKind::PullRequest => EventKind::PullRequest,
        },
        number: file.number,
        title: file.title,
        body: file.body,
        url: file.url,
        repository: file.repository,
        actor: file.actor,
    }
}

/// The request of the run and its run id; the event file is read once and removed, it holds the
/// text of the item.
fn request(args: &[String]) -> Result<(Request, Option<String>), String> {
    let Args {
        mut request,
        event_file,
        run,
    } = parse(args)?;
    if let Some(event_file) = event_file {
        let shown = event_file.display();
        let bytes = std::fs::read(&event_file).map_err(|e| format!("{shown}: {e}"))?;
        let _ = std::fs::remove_file(&event_file);
        let file: ScriptEvent =
            serde_json::from_slice(&bytes).map_err(|e| format!("{shown}: {e}"))?;
        request.event = Some(event(file));
    }
    Ok((request, run))
}

/// The workflow of the request, when it is the trusted content and a gh-aw workflow with
/// `safe-outputs`. Another content is refused by the runner, which reads the file again.
fn with_safe_outputs(request: &Request) -> Option<(Script, serde_json::Value)> {
    let path = Path::new(&request.script);
    let bytes = std::fs::read(path).ok()?;
    let expected = request.expect_sha256.as_deref()?;
    if !poimen_core::trust::sha256_hex(&bytes).eq_ignore_ascii_case(expected) {
        return None;
    }
    let script = agent_scripts::dir::load_bytes(path, bytes).ok()?.ok()?;
    if script.kind != Kind::GhAw {
        return None;
    }
    let value = serde_json::to_value(script.extra.get("safe-outputs")?).ok()?;
    Some((script, value))
}

/// The `--mcp-config` of the run: the one server `safeoutputs`.
fn mcp_config(exe: &Path, run: &str, dir: &Path, socket: &Path) -> String {
    serde_json::json!({"mcpServers": {(safe_outputs::SERVER_NAME): {
        "type": "stdio",
        "command": exe.to_string_lossy(),
        "args": safe_outputs::args(run, dir, socket),
    }}})
    .to_string()
}

/// `claude` with the safe-output server and its declared tools allowed. The runner adds
/// `isolate_args` as they are, so the JSON reaches `claude` unexpanded. A definition without
/// `isolate_args` stays without, so the runner still refuses it.
fn with_tools(mut claude: Harness, mcp_config: &str, declared: &[SafeOutputDeclared]) -> Harness {
    if claude.isolate_args.is_empty() {
        return claude;
    }
    claude
        .isolate_args
        .extend(["--mcp-config".to_owned(), mcp_config.to_owned()]);
    for output in declared {
        claude.isolate_args.extend([
            "--allowedTools".to_owned(),
            format!("mcp__{}__{}", safe_outputs::SERVER_NAME, output.kind.tool()),
        ]);
    }
    claude
}

/// `claude` for a triggered run with the safe-output server (#2200, ADR 0040): the limits of the
/// library stay, the empty MCP configuration is replaced by the one server and its declared tools
/// are allowed. `--safe-mode` goes, it drops every MCP server, also one of `--mcp-config`; the
/// other arguments and the environment the scheduler sets still keep the settings, memory files,
/// hooks, plugins and MCP servers of the user and the repository out.
fn with_triggered_tools(
    mut claude: Harness,
    mcp_config: &str,
    declared: &[SafeOutputDeclared],
) -> Result<Harness, String> {
    // A definition without limits stays without, so the runner refuses it.
    let Some(limits) = claude.triggered.as_mut() else {
        return Ok(claude);
    };
    let value = limits
        .args
        .iter()
        .position(|a| a == "--mcp-config")
        .and_then(|i| limits.args.get_mut(i + 1))
        .ok_or("the triggered run of claude has no --mcp-config to fill")?;
    mcp_config.clone_into(value);
    limits.args.retain(|a| a != "--safe-mode");
    for output in declared {
        limits.args.extend([
            "--allowedTools".to_owned(),
            format!("mcp__{}__{}", safe_outputs::SERVER_NAME, output.kind.tool()),
        ]);
    }
    Ok(claude)
}

/// Registers the run with the server and returns the harness that gets its safe-output tools;
/// `None` for a workflow without `safe-outputs` or with another harness than `claude`.
fn safe_output_host(request: &Request, run: Option<&str>) -> Result<Option<Harness>, String> {
    let Some((script, value)) = with_safe_outputs(request) else {
        return Ok(None);
    };
    if script.harness != "claude" {
        return Ok(None);
    }
    let run = run.ok_or("--run is missing for a workflow with safe-outputs")?;
    let config = agent_scripts::dir::user_config_dir().map(|d| d.join("config.json"));
    let claude = harness::find("claude", &[], config.as_deref())?;
    let found = poimen_core::gh_aw::safe_outputs(&value);
    let socket = poimen_protocol::terminal_socket_path();
    let dir = std::path::absolute(&request.dir).map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let repository = match &request.event {
        Some(event) => Some(event.repository.clone()),
        None => poimen_core::github::repo_of(&dir).map(|r| format!("{}/{}", r.owner, r.name)),
    };
    let registered = SafeOutputRun {
        run: run.to_owned(),
        terminal_id: std::env::var(poimen_protocol::ENV_TERMINAL_ID).ok(),
        workflow: request.script.clone(),
        repository,
        number: request.event.as_ref().map(|e| e.number),
        declared: found.declared.clone(),
        unsupported: found.unsupported,
        items: Vec::new(),
        dir: Some(dir.display().to_string()),
        triggered: request.triggered,
        ended_ms: None,
        expired: false,
        lost: false,
    };
    poimen_client::Client::new(&socket)
        .request("scripts.safe_outputs_start", serde_json::json!(registered))
        .map_err(|e| format!("the safe outputs cannot be collected: {e}"))?;
    let config = mcp_config(&exe, run, &dir, &socket);
    if request.triggered {
        return with_triggered_tools(claude, &config, &found.declared).map(Some);
    }
    Ok(Some(with_tools(claude, &config, &found.declared)))
}

/// The number of the signal that cancelled the run, 0 for none.
#[derive(Default)]
struct Cancel {
    flag: Arc<AtomicBool>,
    signal: Arc<AtomicUsize>,
}

/// The harness has a session of its own and would go on without us, so closing the pane (SIGHUP)
/// cancels it too.
#[cfg(unix)]
fn on_signals() -> std::io::Result<Cancel> {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM};
    use signal_hook::flag;

    let cancel = Cancel::default();
    for signal in [SIGINT, SIGTERM, SIGHUP, SIGQUIT] {
        // in this order: the number is there when the flag is seen
        flag::register_usize(signal, cancel.signal.clone(), signal as usize)?;
        flag::register(signal, cancel.flag.clone())?;
    }
    Ok(cancel)
}

#[cfg(windows)]
fn on_signals() -> std::io::Result<Cancel> {
    let cancel = Cancel::default();
    let (flag, signal) = (cancel.flag.clone(), cancel.signal.clone());
    ctrlc::set_handler(move || {
        signal.store(2, Ordering::SeqCst);
        flag.store(true, Ordering::SeqCst);
    })
    .map_err(std::io::Error::other)?;
    Ok(cancel)
}

/// Text of a file may come from a repository: one line, no terminal escapes.
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// Text of an agent may try to steer the terminal: only lines and tabs pass to one.
fn for_terminal(text: &str, terminal: bool) -> String {
    if !terminal {
        return text.to_owned();
    }
    text.chars()
        .filter(|&c| !c.is_control() || c == '\n' || c == '\t')
        .collect()
}

fn exit_code(outcome: &Outcome, signal: usize) -> u8 {
    match outcome.record.status {
        Status::Ok => 0,
        Status::Failed => FAILED,
        Status::Error => 4,
        Status::Timeout => 5,
        Status::Refused if outcome.usage => INVALID,
        Status::Refused => 6,
        Status::Cancelled => 128 + u8::try_from(signal).unwrap_or(0),
    }
}

/// The line `agent-scripts run` prints for the tools a triggered run left out.
fn dropped_line(tools: &[String]) -> Option<String> {
    (!tools.is_empty()).then(|| {
        format!(
            "warning: not given to a triggered run: {}",
            tools.join(", ")
        )
    })
}

fn print(outcome: &Outcome) {
    let mut stderr = std::io::stderr();
    for warning in &outcome.warnings {
        let _ = writeln!(stderr, "{}", clean(&format!("warning: {warning}")));
    }
    let harness = for_terminal(&outcome.stderr, stderr.is_terminal());
    let _ = stderr.write_all(harness.as_bytes());
    if !harness.is_empty() && !harness.ends_with('\n') {
        let _ = writeln!(stderr);
    }
    if let Some(warning) = &outcome.events_warning {
        let _ = writeln!(stderr, "{}", clean(&format!("warning: {warning}")));
    }
    let mut stdout = std::io::stdout();
    let terminal = stdout.is_terminal();
    let text = for_terminal(&outcome.record.text, terminal);
    let _ = stdout.write_all(text.as_bytes());
    if terminal && !text.is_empty() && !text.ends_with('\n') {
        let _ = writeln!(stdout);
    }
    let _ = stdout.flush();
    if let Some(line) = dropped_line(&outcome.record.dropped_tools) {
        let _ = writeln!(stderr, "{}", clean(&line));
    }
    if outcome.record.status != Status::Ok {
        let status = outcome.record.status.as_str();
        let line = match &outcome.reason {
            Some(reason) => format!("{status}: {reason}"),
            None => status.to_owned(),
        };
        let _ = writeln!(stderr, "{}", clean(&line));
    }
}

/// Runs the subcommand with the arguments after `script-run`; the exit code of the process.
pub fn run(args: &[String]) -> u8 {
    let (request, run) = match request(args) {
        Ok(request) => request,
        Err(e) => {
            eprintln!("error: {}", clean(&e));
            return INVALID;
        }
    };
    let mut host = Host::user();
    match safe_output_host(&request, run.as_deref()) {
        Ok(Some(claude)) => host.harnesses.push(claude),
        Ok(None) => {}
        Err(e) => {
            eprintln!("error: {}", clean(&e));
            return FAILED;
        }
    }
    // The agent-events run of the run is the run of its safe outputs.
    if run.is_some() {
        host.events_run = run;
    }
    let cancel = match on_signals() {
        Ok(cancel) => cancel,
        Err(e) => {
            eprintln!("error: cannot handle signals: {e}");
            return FAILED;
        }
    };
    let outcome = agent_scripts::run::run(&request, &host, &cancel.flag);
    print(&outcome);
    exit_code(&outcome, cancel.signal.load(Ordering::SeqCst))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn the_request_carries_the_event_of_the_file_and_the_file_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("event.json");
        std::fs::write(
            &file,
            r#"{"kind":"pull_request","number":7,"title":"T","body":"B","url":"u","repository":"o/r","actor":"me"}"#,
        )
        .unwrap();
        let (request, run) = request(&args(&[
            "/r/.github/workflows/a.md",
            "--expect-sha256=ab",
            "--dir=/r",
            "--input=focus=a=b",
            &format!("--event-file={}", file.display()),
        ]))
        .unwrap();
        assert_eq!(run, None);
        assert_eq!(request.script, "/r/.github/workflows/a.md");
        assert_eq!(request.expect_sha256.as_deref(), Some("ab"));
        assert_eq!(request.inputs["focus"], "a=b");
        assert!(!request.triggered);
        assert_eq!(
            request.event,
            Some(Event {
                kind: EventKind::PullRequest,
                number: 7,
                title: "T".into(),
                body: "B".into(),
                url: "u".into(),
                repository: "o/r".into(),
                actor: "me".into(),
            })
        );
        assert!(!file.exists());
    }

    #[test]
    fn the_tools_a_triggered_run_left_out_are_named() {
        assert_eq!(
            dropped_line(&args(&["Bash", "WebFetch"])).as_deref(),
            Some("warning: not given to a triggered run: Bash, WebFetch")
        );
        assert_eq!(dropped_line(&[]), None);
    }

    #[test]
    fn a_run_without_a_hash_or_with_an_unknown_argument_does_not_start() {
        let parsed = |list: &[&str]| parse(&args(list)).err();
        assert_eq!(
            parsed(&["a.md", "--dir=/r", "--event-file=/e"]).as_deref(),
            Some("--expect-sha256 is missing")
        );
        assert_eq!(
            parsed(&["a.md", "--expect-sha256=ab"]).as_deref(),
            Some("--dir is missing")
        );
        assert_eq!(
            parsed(&["a.md", "--watch"]).as_deref(),
            Some("unknown argument --watch")
        );
    }

    #[test]
    fn a_workflow_with_safe_outputs_runs_without_an_event_under_the_run_id_of_the_app() {
        let (request, run) = request(&args(&[
            "/r/.github/workflows/a.md",
            "--expect-sha256=ab",
            "--dir=/r",
            "--run=20261217-a-1",
        ]))
        .unwrap();
        assert_eq!(request.event, None);
        assert_eq!(run.as_deref(), Some("20261217-a-1"));
    }

    fn declared(kind: poimen_protocol::SafeOutputKind) -> SafeOutputDeclared {
        SafeOutputDeclared {
            kind,
            max: 1,
            title_prefix: None,
            labels: Vec::new(),
            allowed: Vec::new(),
            target: None,
        }
    }

    fn claude() -> Harness {
        harness::builtins().remove(0)
    }

    fn argv_of(harness: &Harness) -> Vec<String> {
        harness
            .argv(harness::Call {
                model: None,
                max_turns: None,
                tools: &["Read".to_owned()],
                prompt: "{dir} p",
            })
            .unwrap()
    }

    #[test]
    fn claude_gets_the_safe_output_server_and_only_the_declared_tools() {
        use poimen_protocol::SafeOutputKind::{AddComment, CreateIssue};
        let config = mcp_config(
            Path::new("/opt/poimen/poimen-server"),
            "run-1",
            Path::new("/r"),
            Path::new("/run/user/1/poimen/server.sock"),
        );
        assert_eq!(
            config,
            r#"{"mcpServers":{"safeoutputs":{"args":["safe-outputs","--run=run-1","--dir=/r","--socket=/run/user/1/poimen/server.sock"],"command":"/opt/poimen/poimen-server","type":"stdio"}}}"#
        );
        let with = with_tools(
            claude(),
            "{\"mcpServers\":{}}",
            &[declared(CreateIssue), declared(AddComment)],
        );
        assert_eq!(
            argv_of(&with),
            [
                "claude",
                "--setting-sources",
                "user",
                "--strict-mcp-config",
                "--mcp-config",
                "{\"mcpServers\":{}}",
                "--allowedTools",
                "mcp__safeoutputs__create_issue",
                "--allowedTools",
                "mcp__safeoutputs__add_comment",
                "--tools",
                "Read",
                "--allowedTools",
                "Read",
                "-p",
                "{dir} p",
            ]
        );
    }

    #[test]
    fn a_claude_definition_without_isolation_gets_no_tools_and_stays_refused() {
        let bare = Harness {
            isolate_args: Vec::new(),
            ..claude()
        };
        let with = with_tools(
            bare,
            "{}",
            &[declared(poimen_protocol::SafeOutputKind::CreateIssue)],
        );
        assert!(with.isolate_args.is_empty());
        assert!(
            with.argv(harness::Call {
                model: None,
                max_turns: None,
                tools: &[],
                prompt: "p",
            })
            .is_err()
        );
    }

    #[test]
    fn a_triggered_claude_keeps_its_limits_and_gets_only_the_safe_output_server() {
        use poimen_protocol::SafeOutputKind::CreateIssue;
        let with = with_triggered_tools(claude(), "{config}", &[declared(CreateIssue)]).unwrap();
        // The whole list: an argument the library adds or drops is looked at here.
        assert_eq!(
            with.triggered.unwrap().args,
            [
                "--restricted",
                "--setting-sources",
                "",
                "--strict-mcp-config",
                "--mcp-config",
                "{config}",
                "--disable-slash-commands",
                "--permission-mode",
                "dontAsk",
                "--permission-prompts",
                "none",
                "--output-format",
                "json",
                "--allowedTools",
                "mcp__safeoutputs__create_issue",
            ]
        );
        assert_eq!(with.isolate_args, claude().isolate_args);
    }

    #[test]
    fn only_the_trusted_content_of_a_gh_aw_workflow_counts_for_safe_outputs() {
        let dir = tempfile::tempdir().unwrap();
        let workflows = dir.path().join(".github/workflows");
        std::fs::create_dir_all(&workflows).unwrap();
        let file = workflows.join("a.md");
        let text = "---\non:\n  workflow_dispatch:\nengine: claude\nsafe-outputs:\n  create-issue:\n    max: 2\n---\nFile it.\n";
        std::fs::write(&file, text).unwrap();
        let request = |sha: &str| Request {
            script: file.display().to_string(),
            dir: dir.path().to_owned(),
            expect_sha256: Some(sha.to_owned()),
            ..Request::default()
        };
        // `sha256sum` of the text above.
        let sha = "900b4f8dea3ed18ca780cd660ea7895ba16bbe441a4619996fac61522c7728e1";
        let (script, value) = with_safe_outputs(&request(sha)).unwrap();
        assert_eq!(script.harness, "claude");
        assert_eq!(value, serde_json::json!({"create-issue": {"max": 2}}));
        assert!(with_safe_outputs(&request(&"0".repeat(64))).is_none());
    }
}
