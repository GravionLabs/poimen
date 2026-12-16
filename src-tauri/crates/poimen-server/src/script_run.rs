//! `poimen-server script-run`: a gh-aw workflow run on an issue or a pull request (ADR 0038). The
//! `agent-scripts` binary has no way to take the event of a run, its library has; the app starts
//! this in a pane where it starts the runner otherwise. Output and exit codes are the runner's
//! (ADR 0019).

use std::collections::BTreeMap;
use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use agent_scripts::expand::{Event, EventKind};
use agent_scripts::run::{Host, Outcome, Request, Status};
use poimen_protocol::{ScriptEvent, ScriptEventKind};

const INVALID: u8 = 2;
const FAILED: u8 = 3;

struct Args {
    request: Request,
    event_file: PathBuf,
}

/// The arguments the app builds (`scripts_run.rs`): the file, then only the joined `--x=` forms.
fn parse(args: &[String]) -> Result<Args, String> {
    let (script, rest) = args.split_first().ok_or("the script file is missing")?;
    let (mut hash, mut dir, mut event_file) = (None, None, None);
    let mut inputs = BTreeMap::new();
    for arg in rest {
        if let Some(value) = arg.strip_prefix("--expect-sha256=") {
            hash = Some(value.to_owned());
        } else if let Some(value) = arg.strip_prefix("--dir=") {
            dir = Some(PathBuf::from(value));
        } else if let Some(value) = arg.strip_prefix("--event-file=") {
            event_file = Some(PathBuf::from(value));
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
            ..Request::default()
        },
        event_file: event_file.ok_or("--event-file is missing")?,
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

/// The request of the run; the event file is read once and removed, it holds the text of the item.
fn request(args: &[String]) -> Result<Request, String> {
    let Args {
        mut request,
        event_file,
    } = parse(args)?;
    let shown = event_file.display();
    let bytes = std::fs::read(&event_file).map_err(|e| format!("{shown}: {e}"))?;
    let _ = std::fs::remove_file(&event_file);
    let file: ScriptEvent = serde_json::from_slice(&bytes).map_err(|e| format!("{shown}: {e}"))?;
    request.event = Some(event(file));
    Ok(request)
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
    let request = match request(args) {
        Ok(request) => request,
        Err(e) => {
            eprintln!("error: {}", clean(&e));
            return INVALID;
        }
    };
    let cancel = match on_signals() {
        Ok(cancel) => cancel,
        Err(e) => {
            eprintln!("error: cannot handle signals: {e}");
            return FAILED;
        }
    };
    let outcome = agent_scripts::run::run(&request, &Host::user(), &cancel.flag);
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
        let request = request(&args(&[
            "/r/.github/workflows/a.md",
            "--expect-sha256=ab",
            "--dir=/r",
            "--input=focus=a=b",
            &format!("--event-file={}", file.display()),
        ]))
        .unwrap();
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
    fn a_run_without_a_hash_or_with_an_unknown_argument_does_not_start() {
        let parsed = |list: &[&str]| parse(&args(list)).err();
        assert_eq!(
            parsed(&["a.md", "--dir=/r", "--event-file=/e"]).as_deref(),
            Some("--expect-sha256 is missing")
        );
        assert_eq!(
            parsed(&["a.md", "--triggered"]).as_deref(),
            Some("unknown argument --triggered")
        );
    }
}
