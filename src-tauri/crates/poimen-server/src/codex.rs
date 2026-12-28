//! Codex CLI integration: the `notify` program and the lifecycle hooks that report the agent
//! state to the server, and the installer that registers both in `~/.codex/config.toml` next to
//! whatever is there.
//!
//! Codex has no OSC 7501 status (checked, see `docs/agents/agents-and-hooks/integrations.md`). Checked against
//! the source of Codex CLI 0.174.0 (tag `rust-v0.174.0`, `codex-rs/hooks`):
//! - `notify`: one program in `config.toml` that Codex runs after a turn with the event as one
//!   JSON argument appended to its own arguments (`{"type": "agent-turn-complete", "thread-id":
//!   …}`), not on stdin. It gives `done` and the session id.
//! - Hooks (feature `hooks`, stable and on by default): `[[hooks.<Event>]]` matcher groups with
//!   `[[hooks.<Event>.hooks]]` command handlers, run by a shell with one JSON object on stdin
//!   (`hook_event_name`, `session_id`, `turn_id`, `tool_name`, `tool_input`, …).
//!   `SessionStart` is idle, `UserPromptSubmit` and `PostToolUse` working, `PermissionRequest`
//!   blocked, `Stop` done, `Interrupt` idle and `SessionEnd` gone. Codex runs a hook it did not
//!   ship only after the user trusted it in Codex; poimen never writes that trust.
//!
//! The models of Codex are not read from the hooks; the session file is read as a transcript by
//! `poimen_core::codex`.
//!
//! `notify` takes exactly one program, so a program the user set is never replaced: `install`
//! refuses and says so. The file is edited as TOML text (`toml_edit`): every other key, every
//! hook of the user and every comment stays as it was.

use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use poimen_protocol::{AgentStatus, Channel, TerminalReportAgent};
use serde_json::Value;
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, Value as TomlValue, value};

use crate::claude::{HookStatus, Report};
use crate::hook::{HookEnv, Outcome};

/// The one `notify` event poimen reads.
pub const NOTIFY_EVENT: &str = "agent-turn-complete";
/// The hook events poimen registers (keys of `[hooks]`).
pub const HOOK_EVENTS: [&str; 7] = [
    "SessionStart",
    "UserPromptSubmit",
    "PostToolUse",
    "PermissionRequest",
    "Stop",
    "Interrupt",
    "SessionEnd",
];
/// Everything `install` registers: the `notify` event and [`HOOK_EVENTS`].
pub const EVENTS: [&str; 8] = [
    NOTIFY_EVENT,
    "SessionStart",
    "UserPromptSubmit",
    "PostToolUse",
    "PermissionRequest",
    "Stop",
    "Interrupt",
    "SessionEnd",
];
/// Seconds Codex waits for a hook (its default is 600).
const HOOK_TIMEOUT_SECS: i64 = 10;

fn non_empty<'a>(payload: &'a Value, key: &str) -> Option<&'a str> {
    payload
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

fn report(status: AgentStatus, session_id: Option<&str>, message: Option<String>) -> Report {
    Report {
        status,
        session_id: session_id.map(str::to_owned),
        model: None,
        model_only: false,
        fallback_message: message.is_some(),
        question: None,
        message,
    }
}

/// Maps a payload to a report. A `notify` payload (`type`) of `agent-turn-complete` is `done`; a
/// hook payload maps its `hook_event_name` (or `event_hint`, the event the hook was registered
/// for) as the module says. Subagent payloads (an `agent_id`) and everything else give `None`.
pub fn map_hook(event_hint: Option<&str>, payload: &Value) -> Option<Report> {
    if !payload.is_object() {
        return None;
    }
    if let Some(kind) = payload.get("type") {
        return (kind.as_str()? == NOTIFY_EVENT)
            .then(|| report(AgentStatus::Done, non_empty(payload, "thread-id"), None));
    }
    if payload.get("agent_id").is_some_and(|v| !v.is_null()) {
        return None;
    }
    let event = non_empty(payload, "hook_event_name").or(event_hint)?;
    let status = match event {
        "SessionStart" | "Interrupt" => AgentStatus::Idle,
        "UserPromptSubmit" | "PostToolUse" => AgentStatus::Working,
        "PermissionRequest" => AgentStatus::Blocked,
        "Stop" => AgentStatus::Done,
        "SessionEnd" => AgentStatus::Gone,
        _ => return None,
    };
    let message = (status == AgentStatus::Blocked)
        .then(|| {
            crate::claude::permission_message(
                non_empty(payload, "tool_name"),
                payload.get("tool_input"),
            )
        })
        .flatten();
    Some(report(status, non_empty(payload, "session_id"), message))
}

/// The report request for a payload in the terminal `terminal_id`.
pub fn request_for(
    event_hint: Option<&str>,
    terminal_id: &str,
    seq: u64,
    payload: &Value,
) -> Option<TerminalReportAgent> {
    let report = map_hook(event_hint, payload)?;
    Some(TerminalReportAgent {
        terminal_id: terminal_id.to_owned(),
        seq,
        status: report.status,
        agent: Some("codex".into()),
        session_id: report.session_id,
        model: None,
        message: report.message,
        message_fallback: report.fallback_message,
        question: None,
    })
}

/// Runs the hook (see [`crate::hook::run`]). `last_arg` is the last argument of the command: a
/// hook event of [`HOOK_EVENTS`] means a hook, whose payload is on `stdin`; anything else is the
/// JSON argument `notify` appended.
pub fn run_hook(
    stdin: impl Read + Send + 'static,
    last_arg: Option<String>,
    env: &HookEnv,
) -> Outcome {
    match last_arg {
        Some(event) if HOOK_EVENTS.contains(&event.as_str()) => crate::hook::run(
            stdin,
            env,
            &format!("hook codex {event}"),
            move |t, seq, p| request_for(Some(&event), t, seq, p),
        ),
        notify => {
            let bytes = notify.unwrap_or_default().into_bytes();
            crate::hook::run(Cursor::new(bytes), env, "hook codex", |t, seq, p| {
                request_for(None, t, seq, p)
            })
        }
    }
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

/// The shell command of the hook for `event`: `'<exe>' hook codex <event> # poimen-agent-hook`.
pub fn hook_command(exe: &Path, event: &str, channel: Channel) -> String {
    let quoted = exe.display().to_string().replace('\'', r"'\''");
    format!(
        "'{quoted}' hook codex {event} {}",
        crate::claude::marker(channel)
    )
}

/// The text of the config; empty when there is no file.
pub(crate) fn read_text(path: &Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

fn read(path: &Path) -> Result<DocumentMut, String> {
    read_text(path)?
        .parse::<DocumentMut>()
        .map_err(|e| format!("{} is not valid TOML ({e}); left untouched", path.display()))
}

/// Writes through a temp file in the same directory and a rename, keeping the file mode.
pub(crate) fn write_text(path: &Path, text: &str) -> Result<(), String> {
    let err = |e: std::io::Error| format!("cannot write {}: {e}", path.display());
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(err)?;
    let tmp = dir.join(format!(".config.toml.poimen-{}", std::process::id()));
    std::fs::write(&tmp, text).map_err(err)?;
    if let Ok(meta) = std::fs::metadata(path) {
        let _ = std::fs::set_permissions(&tmp, meta.permissions());
    }
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        err(e)
    })
}

fn write(path: &Path, doc: &DocumentMut) -> Result<(), String> {
    write_text(path, &doc.to_string())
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

/// The command of a handler table that is ours for `channel`.
fn our_command(handler: &Table, channel: Channel) -> Option<&str> {
    handler
        .get("command")?
        .as_str()
        .filter(|c| c.contains(" hook codex ") && c.ends_with(crate::claude::marker(channel)))
}

/// The index of our matcher group in the groups of one event.
fn our_group(groups: &ArrayOfTables, channel: Channel) -> Option<usize> {
    groups.iter().position(|group| {
        group
            .get("hooks")
            .and_then(Item::as_array_of_tables)
            .is_some_and(|hs| hs.iter().any(|h| our_command(h, channel).is_some()))
    })
}

/// Checks that `[hooks]` and its events have the shape poimen edits (tables and arrays of
/// tables); anything else is the user's and is not touched.
fn check_hooks_shape(doc: &DocumentMut, path: &Path) -> Result<(), String> {
    let Some(hooks) = doc.get("hooks") else {
        return Ok(());
    };
    let refuse = |what: &str| {
        Err(format!(
            "{} writes {what} in a form poimen does not edit (it writes `[[hooks.<Event>]]` \
             tables); left untouched",
            path.display()
        ))
    };
    let Some(table) = hooks.as_table() else {
        return refuse("`hooks`");
    };
    for event in HOOK_EVENTS {
        if table
            .get(event)
            .is_some_and(|i| i.as_array_of_tables().is_none())
        {
            return refuse(&format!("`hooks.{event}`"));
        }
    }
    Ok(())
}

/// Our matcher group for `event`: one command handler.
fn group_for(exe: &Path, event: &str, channel: Channel) -> Table {
    let mut handler = Table::new();
    handler["type"] = value("command");
    handler["command"] = value(hook_command(exe, event, channel));
    handler["commandWindows"] = value(crate::claude::powershell_command(
        exe,
        &format!("codex {event}"),
        channel,
    ));
    handler["timeout"] = value(HOOK_TIMEOUT_SECS);
    let mut handlers = ArrayOfTables::new();
    handlers.push(handler);
    let mut group = Table::new();
    group.insert("hooks", Item::ArrayOfTables(handlers));
    group
}

/// The handlers of a matcher group as text, to compare two groups (a table does not print its
/// arrays of tables).
fn handlers_of(group: &Table) -> Vec<String> {
    group
        .get("hooks")
        .and_then(Item::as_array_of_tables)
        .map_or_else(Vec::new, |hs| hs.iter().map(Table::to_string).collect())
}

/// Writes our hook for each of [`HOOK_EVENTS`]; a group of ours at another binary is updated in
/// place. Whether anything changed.
fn install_hooks(doc: &mut DocumentMut, exe: &Path, channel: Channel) -> bool {
    let mut changed = false;
    if !doc.contains_key("hooks") {
        let mut table = Table::new();
        table.set_implicit(true);
        doc.insert("hooks", Item::Table(table));
    }
    let Some(hooks) = doc.get_mut("hooks").and_then(Item::as_table_mut) else {
        return false;
    };
    for event in HOOK_EVENTS {
        let wanted = group_for(exe, event, channel);
        let groups = hooks
            .entry(event)
            .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()));
        let Some(groups) = groups.as_array_of_tables_mut() else {
            continue;
        };
        match our_group(groups, channel) {
            Some(i) => {
                let group = groups.get_mut(i).expect("index from position");
                if handlers_of(group) != handlers_of(&wanted) {
                    *group = wanted;
                    changed = true;
                }
            }
            None => {
                groups.push(wanted);
                changed = true;
            }
        }
    }
    changed
}

/// Registers the `notify` program and the hooks, keeping everything else. Idempotent; refuses,
/// without writing anything, when the user set a `notify` program of their own.
pub fn install(
    config_path: &Path,
    exe: &Path,
    channel: Channel,
    _cli: Option<crate::claude::Version>,
) -> Result<(), String> {
    let mut doc = read(config_path)?;
    if doc.contains_key("notify") && !notify_args(&doc).is_some_and(|a| is_ours(&a, channel)) {
        return Err(format!(
            "{} already sets `notify` to a program of yours, and Codex takes only one; \
             poimen leaves it. Call `poimen-server hook codex` from your program, or \
             remove `notify` and install again",
            config_path.display()
        ));
    }
    check_hooks_shape(&doc, config_path)?;
    let mut array = Array::new();
    for arg in notify_command(exe, channel) {
        array.push(arg);
    }
    let wanted = Item::Value(TomlValue::Array(array));
    let mut changed = false;
    match doc.get_mut("notify") {
        // Same command: leave it byte for byte as it is.
        Some(item) if item.to_string().trim() == wanted.to_string().trim() => {}
        // Ours at another path (the app moved): replace the value, keep its place and comment.
        Some(item) => {
            *item = value(wanted.into_value().map_err(|_| "notify")?);
            changed = true;
        }
        None => {
            // Before any table, so it stays a top-level key.
            doc.insert("notify", wanted);
            changed = true;
        }
    }
    changed |= install_hooks(&mut doc, exe, channel);
    if changed {
        write(config_path, &doc)?;
    }
    Ok(())
}

/// Removes our `notify` program and our hooks; a program or a hook of the user's stays. Whether
/// anything was removed.
pub fn uninstall(config_path: &Path, channel: Channel) -> Result<bool, String> {
    let mut doc = read(config_path)?;
    let mut removed = false;
    if notify_args(&doc).is_some_and(|a| is_ours(&a, channel)) {
        doc.remove("notify");
        removed = true;
    }
    if let Some(hooks) = doc.get_mut("hooks").and_then(Item::as_table_mut) {
        for event in HOOK_EVENTS {
            let Some(groups) = hooks.get_mut(event).and_then(Item::as_array_of_tables_mut) else {
                continue;
            };
            while let Some(i) = our_group(groups, channel) {
                groups.remove(i);
                removed = true;
            }
            if groups.is_empty() {
                hooks.remove(event);
            }
        }
        if hooks.is_empty() && hooks.is_implicit() {
            doc.remove("hooks");
        }
    }
    if removed {
        write(config_path, &doc)?;
    }
    Ok(removed)
}

/// The events of [`EVENTS`] whose entry of ours is there with its binary present.
pub fn status(
    config_path: &Path,
    channel: Channel,
    _cli: Option<crate::claude::Version>,
) -> Result<HookStatus, String> {
    let doc = read(config_path)?;
    let mut installed = Vec::new();
    if notify_args(&doc)
        .filter(|a| is_ours(a, channel))
        .is_some_and(|a| Path::new(&a[0]).is_file())
    {
        installed.push(NOTIFY_EVENT);
    }
    let hooks = doc.get("hooks").and_then(Item::as_table);
    for event in HOOK_EVENTS {
        let live = hooks
            .and_then(|h| h.get(event)?.as_array_of_tables())
            .is_some_and(|groups| {
                groups.iter().any(|g| {
                    g.get("hooks")
                        .and_then(Item::as_array_of_tables)
                        .is_some_and(|hs| {
                            hs.iter().any(|h| {
                                our_command(h, channel).is_some_and(crate::claude::binary_present)
                            })
                        })
                })
            });
        if live {
            installed.push(event);
        }
    }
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
        let r = map_hook(None, &complete()).unwrap();
        assert_eq!(
            (r.status, r.session_id.as_deref(), r.message),
            (AgentStatus::Done, Some("th1"), None)
        );
        assert_eq!(
            serde_json::to_value(request_for(None, "t1", 3, &complete()).unwrap()).unwrap(),
            json!({"terminal_id":"t1","seq":3,"status":"done","agent":"codex","session_id":"th1"})
        );
    }

    #[test]
    fn other_and_malformed_payloads_are_ignored() {
        assert!(map_hook(None, &json!({"type": "approval-requested"})).is_none());
        assert!(map_hook(None, &json!({"thread-id": "x"})).is_none());
        assert!(map_hook(None, &json!({"type": 3})).is_none());
        assert!(map_hook(None, &json!("nope")).is_none());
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

    fn hook(event: &str, extra: Value) -> Value {
        let mut p = json!({"session_id": "s1", "turn_id": "u1", "cwd": "/w", "model": "gpt-5",
                           "permission_mode": "default", "transcript_path": null,
                           "hook_event_name": event});
        p.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        p
    }

    #[test]
    fn hook_events_map_to_the_agent_status() {
        let status = |event: &str| map_hook(None, &hook(event, json!({}))).map(|r| r.status);
        assert_eq!(status("SessionStart"), Some(AgentStatus::Idle));
        assert_eq!(status("UserPromptSubmit"), Some(AgentStatus::Working));
        assert_eq!(status("PostToolUse"), Some(AgentStatus::Working));
        assert_eq!(status("PermissionRequest"), Some(AgentStatus::Blocked));
        assert_eq!(status("Stop"), Some(AgentStatus::Done));
        assert_eq!(status("Interrupt"), Some(AgentStatus::Idle));
        assert_eq!(status("SessionEnd"), Some(AgentStatus::Gone));
        assert_eq!(status("PreCompact"), None);
        let r = map_hook(None, &hook("Stop", json!({}))).unwrap();
        assert_eq!(r.session_id.as_deref(), Some("s1"));
        // The registered event is the fallback for a payload without its name.
        let bare = json!({"session_id": "s1"});
        assert_eq!(
            map_hook(Some("UserPromptSubmit"), &bare).map(|r| r.status),
            Some(AgentStatus::Working)
        );
        // A subagent's events are not the pane's.
        let sub = hook(
            "UserPromptSubmit",
            json!({"agent_id": "a1", "agent_type": "w"}),
        );
        assert!(map_hook(None, &sub).is_none());
    }

    #[test]
    fn a_permission_request_is_blocked_with_the_tool_as_message() {
        let p = hook(
            "PermissionRequest",
            json!({"tool_name": "Bash", "tool_input": {"command": "rm -rf build"}}),
        );
        let req = request_for(None, "t1", 1, &p).unwrap();
        assert_eq!(req.status, AgentStatus::Blocked);
        assert!(req.message.as_deref().unwrap().contains("rm -rf build"));
        assert!(req.message_fallback);
    }

    #[test]
    fn install_adds_the_hooks_beside_hooks_of_the_user() {
        let (_dir, exe, path) = setup("hooks");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let theirs = "[[hooks.Stop]]\nmatcher = \"\"\n\n[[hooks.Stop.hooks]]\ntype = \"command\"\n\
                      command = \"/usr/bin/mine\" # keep\n";
        std::fs::write(&path, theirs).unwrap();
        install(&path, &exe, Channel::Stable, None).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let doc: toml_edit::DocumentMut = text.parse().unwrap();
        let stop = doc["hooks"]["Stop"].as_array_of_tables().unwrap();
        assert_eq!(stop.len(), 2);
        assert_eq!(
            stop.get(0).unwrap()["hooks"][0]["command"].as_str(),
            Some("/usr/bin/mine")
        );
        assert_eq!(
            stop.get(1).unwrap()["hooks"][0]["command"].as_str(),
            Some(hook_command(&exe, "Stop", Channel::Stable).as_str())
        );
        for event in HOOK_EVENTS {
            assert!(
                doc["hooks"][event].as_array_of_tables().is_some(),
                "{event}"
            );
        }
        assert!(text.contains("# keep"));
        // The rc channel is refused: `notify` holds the stable one's program.
        install(&path, &exe, Channel::Rc, None).unwrap_err();
        assert!(uninstall(&path, Channel::Stable).unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), theirs);
    }

    #[test]
    fn hooks_in_a_form_poimen_does_not_edit_are_refused() {
        let (_dir, exe, path) = setup("inline");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let theirs = "hooks = { Stop = [] }\n";
        std::fs::write(&path, theirs).unwrap();
        let err = install(&path, &exe, Channel::Stable, None).unwrap_err();
        assert!(err.contains("hooks"), "{err}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), theirs);
    }

    #[test]
    fn a_hook_of_ours_at_a_moved_binary_is_updated_in_place() {
        let (dir, exe, path) = setup("hook-moved");
        install(&path, &exe, Channel::Stable, None).unwrap();
        let other = dir.path().join("other-server");
        std::fs::write(&other, "").unwrap();
        install(&path, &other, Channel::Stable, None).unwrap();
        let doc = read(&path).unwrap();
        let stop = doc["hooks"]["Stop"].as_array_of_tables().unwrap();
        assert_eq!(stop.len(), 1);
        assert_eq!(
            stop.get(0).unwrap()["hooks"][0]["command"].as_str(),
            Some(hook_command(&other, "Stop", Channel::Stable).as_str())
        );
    }
}
