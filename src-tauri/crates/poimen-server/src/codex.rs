//! Codex CLI integration: the `notify` program that reports the agent state to the server, and
//! the installer that registers it in `~/.codex/config.toml` next to whatever is there.
//!
//! Codex has no OSC 7501 status (checked, see `docs/agents/agents-and-hooks.md`), so it reports
//! through `notify`: one program in `config.toml` that Codex runs after a turn with the event as
//! one JSON argument appended to its own arguments (`{"type": "agent-turn-complete",
//! "thread-id": …, "turn-id": …, "cwd": …, "last-assistant-message": …}`), not on stdin. The
//! kind gives `done` and the session id only; Codex has no documented event for working or
//! blocked that `notify` carries. Transcripts and models of Codex are not read.
//!
//! `notify` takes exactly one program, so a program the user set is never replaced: `install`
//! refuses and says so. The file is edited as TOML text (`toml_edit`): every other key and every
//! comment stays as it was.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use poimen_protocol::{AgentStatus, Channel, TerminalReportAgent};
use serde_json::Value;
use toml_edit::{Array, DocumentMut, Item, Value as TomlValue, value};

use crate::claude::{HookStatus, Report};
use crate::hook::{HookEnv, Outcome};

/// The one event poimen reads from `notify`.
pub const EVENTS: [&str; 1] = ["agent-turn-complete"];

/// Maps a `notify` payload to a report: `agent-turn-complete` is `done`; everything else gives
/// `None`.
pub fn map_hook(payload: &Value) -> Option<Report> {
    if payload.get("type")?.as_str()? != "agent-turn-complete" {
        return None;
    }
    let session_id = payload
        .get("thread-id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    Some(Report {
        status: AgentStatus::Done,
        session_id,
        model: None,
        model_only: false,
        message: None,
        fallback_message: false,
    })
}

/// The report request for a payload in the terminal `terminal_id`.
pub fn request_for(terminal_id: &str, seq: u64, payload: &Value) -> Option<TerminalReportAgent> {
    let report = map_hook(payload)?;
    Some(TerminalReportAgent {
        terminal_id: terminal_id.to_owned(),
        seq,
        status: report.status,
        agent: Some("codex".into()),
        session_id: report.session_id,
        model: None,
        message: None,
        message_fallback: false,
    })
}

/// Runs the hook (see [`crate::hook::run`]) on the JSON argument Codex appended to the command.
pub fn run_hook(payload_arg: Option<String>, env: &HookEnv) -> Outcome {
    let bytes = payload_arg.unwrap_or_default().into_bytes();
    crate::hook::run(Cursor::new(bytes), env, "hook codex", request_for)
}

/// `<home>/.codex/config.toml`.
pub fn default_config_path(home: &Path) -> PathBuf {
    home.join(".codex").join("config.toml")
}

/// The argument that marks a `notify` command as ours, per channel (no shell runs it, so a
/// comment cannot).
fn marker(channel: Channel) -> String {
    channel.named("poimen-agent-hook")
}

/// Our `notify` command: `[<exe>, "hook", "codex", <marker>]`; Codex appends the payload.
pub fn notify_command(exe: &Path, channel: Channel) -> Vec<String> {
    vec![
        exe.display().to_string(),
        "hook".into(),
        "codex".into(),
        marker(channel),
    ]
}

fn read(path: &Path) -> Result<DocumentMut, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    text.parse::<DocumentMut>()
        .map_err(|e| format!("{} is not valid TOML ({e}); left untouched", path.display()))
}

fn write(path: &Path, doc: &DocumentMut) -> Result<(), String> {
    let err = |e: std::io::Error| format!("cannot write {}: {e}", path.display());
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(err)?;
    let tmp = dir.join(format!(".config.toml.poimen-{}", std::process::id()));
    std::fs::write(&tmp, doc.to_string()).map_err(err)?;
    if let Ok(meta) = std::fs::metadata(path) {
        let _ = std::fs::set_permissions(&tmp, meta.permissions());
    }
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        err(e)
    })
}

/// The strings of the `notify` array, `None` when the key is missing or not an array of strings.
fn notify_args(doc: &DocumentMut) -> Option<Vec<String>> {
    doc.get("notify")?
        .as_array()?
        .iter()
        .map(|v| v.as_str().map(str::to_owned))
        .collect()
}

/// Whether `notify` is a command of ours for `channel`.
fn is_ours(args: &[String], channel: Channel) -> bool {
    matches!(args, [_, hook, kind, mark, ..]
        if hook == "hook" && kind == "codex" && *mark == marker(channel))
}

/// Registers the `notify` program, keeping everything else. Idempotent; refuses when the user
/// set a `notify` program of their own.
pub fn install(
    config_path: &Path,
    exe: &Path,
    channel: Channel,
    _cli: Option<crate::claude::Version>,
) -> Result<(), String> {
    let mut doc = read(config_path)?;
    if doc.contains_key("notify") {
        match notify_args(&doc) {
            Some(args) if is_ours(&args, channel) => {}
            _ => {
                return Err(format!(
                    "{} already sets `notify` to a program of yours, and Codex takes only one; \
                     poimen leaves it. Call `poimen-server hook codex` from your program, or \
                     remove `notify` and install again",
                    config_path.display()
                ));
            }
        }
    }
    let mut array = Array::new();
    for arg in notify_command(exe, channel) {
        array.push(arg);
    }
    let wanted = Item::Value(TomlValue::Array(array));
    // Same command: leave the file byte for byte as it is.
    if doc
        .get("notify")
        .is_some_and(|n| n.to_string().trim() == wanted.to_string().trim())
    {
        return Ok(());
    }
    if doc.contains_key("notify") {
        // Ours at another path (the app moved): replace the value, keep its place and comment.
        if let Some(item) = doc.get_mut("notify") {
            *item = value(wanted.into_value().map_err(|_| "notify")?);
        }
    } else {
        doc["notify"] = wanted;
    }
    write(config_path, &doc)
}

/// Removes our `notify` program; a program of the user's stays. Whether anything was removed.
pub fn uninstall(config_path: &Path, channel: Channel) -> Result<bool, String> {
    let mut doc = read(config_path)?;
    if !notify_args(&doc).is_some_and(|a| is_ours(&a, channel)) {
        return Ok(false);
    }
    doc.remove("notify");
    write(config_path, &doc)?;
    Ok(true)
}

/// [`EVENTS`] when our `notify` is there with its binary present.
pub fn status(
    config_path: &Path,
    channel: Channel,
    _cli: Option<crate::claude::Version>,
) -> Result<HookStatus, String> {
    let doc = read(config_path)?;
    let installed = notify_args(&doc)
        .filter(|a| is_ours(a, channel))
        .filter(|a| Path::new(&a[0]).is_file())
        .map_or_else(Vec::new, |_| EVENTS.to_vec());
    Ok(HookStatus::new(installed, &EVENTS))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn complete() -> Value {
        json!({"type": "agent-turn-complete", "thread-id": "th1", "turn-id": "u1", "cwd": "/w",
               "input-messages": ["hi"], "last-assistant-message": "done"})
    }

    #[test]
    fn a_finished_turn_is_done_with_its_thread_as_session() {
        let r = map_hook(&complete()).unwrap();
        assert_eq!(
            (r.status, r.session_id.as_deref(), r.message),
            (AgentStatus::Done, Some("th1"), None)
        );
        assert_eq!(
            serde_json::to_value(request_for("t1", 3, &complete()).unwrap()).unwrap(),
            json!({"terminal_id":"t1","seq":3,"status":"done","agent":"codex","session_id":"th1"})
        );
    }

    #[test]
    fn other_and_malformed_payloads_are_ignored() {
        assert!(map_hook(&json!({"type": "approval-requested"})).is_none());
        assert!(map_hook(&json!({"thread-id": "x"})).is_none());
        assert!(map_hook(&json!({"type": 3})).is_none());
        assert!(map_hook(&json!("nope")).is_none());
    }

    fn setup(name: &str) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::Builder::new()
            .prefix(&format!("poimen-codex-{name}-"))
            .tempdir()
            .unwrap();
        let exe = dir.path().join("poimen-server");
        std::fs::write(&exe, "").unwrap();
        let path = dir.path().join(".codex").join("config.toml");
        (dir, exe, path)
    }

    const THEIRS: &str =
        "# my codex\nmodel = \"gpt-5\" # the model\n\n[tui]\nnotifications = true\n";

    #[test]
    fn install_keeps_every_other_key_and_is_idempotent() {
        let (_dir, exe, path) = setup("install");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, THEIRS).unwrap();
        install(&path, &exe, Channel::Stable, None).unwrap();
        let first = std::fs::read_to_string(&path).unwrap();
        install(&path, &exe, Channel::Stable, None).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), first);
        let doc: toml_edit::DocumentMut = first.parse().unwrap();
        assert_eq!(doc["model"].as_str(), Some("gpt-5"));
        assert_eq!(doc["tui"]["notifications"].as_bool(), Some(true));
        assert!(first.contains("# my codex") && first.contains("# the model"));
        assert_eq!(
            notify_args(&doc).unwrap(),
            notify_command(&exe, Channel::Stable)
        );
        let s = status(&path, Channel::Stable, None).unwrap();
        assert_eq!((s.installed, s.missing), (EVENTS.to_vec(), vec![]));
        assert!(
            status(&path, Channel::Rc, None)
                .unwrap()
                .installed
                .is_empty()
        );
        assert!(uninstall(&path, Channel::Stable).unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), THEIRS);
        assert!(!uninstall(&path, Channel::Stable).unwrap());
    }

    #[test]
    fn a_missing_file_is_created_and_a_moved_binary_is_updated() {
        let (dir, exe, path) = setup("moved");
        install(&path, &exe, Channel::Stable, None).unwrap();
        let other = dir.path().join("other-server");
        std::fs::write(&other, "").unwrap();
        install(&path, &other, Channel::Stable, None).unwrap();
        let doc = read(&path).unwrap();
        assert_eq!(
            notify_args(&doc).unwrap(),
            notify_command(&other, Channel::Stable)
        );
    }

    #[test]
    fn a_notify_program_of_the_user_is_not_replaced() {
        let (_dir, exe, path) = setup("foreign");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let theirs = "notify = [\"/usr/bin/mine\", \"--x\"]\n";
        std::fs::write(&path, theirs).unwrap();
        let err = install(&path, &exe, Channel::Stable, None).unwrap_err();
        assert!(err.contains("notify") && err.contains("only one"), "{err}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), theirs);
        assert!(!uninstall(&path, Channel::Stable).unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), theirs);
        assert!(
            status(&path, Channel::Stable, None)
                .unwrap()
                .installed
                .is_empty()
        );
        // The other channel's entry is a program of someone else too.
        std::fs::write(
            &path,
            format!(
                "notify = [\"/x\", \"hook\", \"codex\", \"{}\"]\n",
                marker(Channel::Rc)
            ),
        )
        .unwrap();
        assert!(install(&path, &exe, Channel::Stable, None).is_err());
    }

    #[test]
    fn a_config_that_is_not_toml_is_refused() {
        let (_dir, exe, path) = setup("bad");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "model = [").unwrap();
        assert!(install(&path, &exe, Channel::Stable, None).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "model = [");
    }
}
