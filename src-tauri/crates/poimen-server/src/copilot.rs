//! GitHub Copilot CLI integration: the hook that reports the agent state to the server, and the
//! installer that writes it as `~/.copilot/hooks/poimen-agent-state.json` (a file of our own,
//! so herdr's hook and the user's settings stay untouched; `poimen-rc-agent-state.json` on rc).
//!
//! The hook is `poimen-server hook copilot <event>`. Copilot CLI sends camelCase payloads
//! (`sessionId`, `notificationType`) without the event name when the hook file uses camelCase
//! event keys, and the PascalCase style (`hook_event_name`, `session_id`, `notification_type`)
//! otherwise; both are accepted, and the event given on the command line is the fallback.
//! Permission prompts are reported by the `notification` hook (`notificationType`
//! `permission_prompt`, checked in Copilot CLI 1.0.71), so no `preToolUse` fallback is needed.

use std::path::{Path, PathBuf};

use poimen_protocol::{AgentStatus, Channel, TerminalReportAgent};
use serde_json::{Map, Value, json};

use crate::claude::Report;
use crate::hook::{HookEnv, Outcome};

/// The hook events poimen registers (camelCase keys of the hook file). An older Copilot CLI
/// could not be checked for a hook file with an event it does not know (1.0.114 is the one
/// tested), so there is no version gate as for Claude Code.
pub const EVENTS: [&str; 9] = [
    "sessionStart",
    "userPromptSubmitted",
    "notification",
    "postToolUse",
    "agentStop",
    "sessionEnd",
    "permissionRequest",
    "errorOccurred",
    "postToolUseFailure",
];
/// Seconds Copilot CLI waits for the hook before giving up on it.
const HOOK_TIMEOUT_SECS: u64 = 2;
/// The hook file of `channel`: `poimen-agent-state.json`, on rc `poimen-rc-agent-state.json`, so
/// the hooks of both installations coexist. Its commands carry [`crate::claude::marker`], by
/// which status and uninstall know the file is ours.
pub fn file_name(channel: Channel) -> String {
    format!("{}-agent-state.json", channel.named("poimen"))
}

fn first_str<'a>(payload: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|k| payload.get(*k).and_then(Value::as_str))
        .filter(|s| !s.is_empty())
}

/// `sessionStart`, `SessionStart`, `session_start` all compare equal.
fn normalize(event: &str) -> String {
    event
        .chars()
        .filter(|c| *c != '_' && *c != '-')
        .collect::<String>()
        .to_ascii_lowercase()
}

/// Maps a hook payload to a report: `sessionStart` idle, `agentStop` done,
/// `userPromptSubmitted`/`postToolUse`/`postToolUseFailure` working, a `permission_prompt`
/// notification or a `permissionRequest` blocked, `errorOccurred` error, `sessionEnd` gone. `event_hint` is the event the hook was registered for; the payload's own
/// event name wins. Subagent events (an `agentId`/`agent_id`) and everything else give `None`.
pub fn map_hook(event_hint: Option<&str>, payload: &Value) -> Option<Report> {
    if !payload.is_object() {
        return None;
    }
    if ["agentId", "agent_id"]
        .iter()
        .any(|k| payload.get(*k).is_some_and(|v| !v.is_null()))
    {
        return None;
    }
    let event = first_str(payload, &["hook_event_name", "hookEventName"]).or(event_hint)?;
    let status = match normalize(event).as_str() {
        "sessionstart" => AgentStatus::Idle,
        "agentstop" | "stop" => AgentStatus::Done,
        "userpromptsubmitted" | "userpromptsubmit" | "posttooluse" | "posttoolusefailure" => {
            AgentStatus::Working
        }
        "permissionrequest" => AgentStatus::Blocked,
        "erroroccurred" => AgentStatus::Error,
        "notification" => match first_str(payload, &["notification_type", "notificationType"]) {
            Some("permission_prompt") => AgentStatus::Blocked,
            _ => return None,
        },
        "sessionend" => AgentStatus::Gone,
        _ => return None,
    };
    let session_id = first_str(payload, &["session_id", "sessionId"]).map(str::to_owned);
    let permission = normalize(event) == "permissionrequest";
    let message = if permission {
        let input = ["toolInput", "tool_input", "toolArgs", "tool_args"]
            .iter()
            .find_map(|k| payload.get(*k));
        // `toolArgs` of the camelCase style may be a JSON string.
        let parsed = input
            .and_then(Value::as_str)
            .and_then(|s| serde_json::from_str::<Value>(s).ok());
        crate::claude::permission_message(
            first_str(payload, &["toolName", "tool_name"]),
            parsed.as_ref().or(input),
        )
    } else {
        (status == AgentStatus::Blocked)
            .then(|| first_str(payload, &["message"]).and_then(poimen_protocol::clean_message))
            .flatten()
    };
    Some(Report {
        status,
        session_id,
        model: None,
        model_only: false,
        message,
        fallback_message: permission,
        question: None,
    })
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
        agent: Some("copilot".into()),
        session_id: report.session_id,
        model: None,
        message: report.message,
        message_fallback: report.fallback_message,
        question: None,
    })
}

/// Runs the hook for `event` (see [`crate::hook::run`]).
pub fn run_hook(
    stdin: impl std::io::Read + Send + 'static,
    event: Option<String>,
    env: &HookEnv,
) -> Outcome {
    let what = match event.as_deref() {
        Some(event) => format!("hook copilot {event}"),
        None => "hook copilot".to_owned(),
    };
    crate::hook::run(stdin, env, &what, move |t, seq, p| {
        request_for(event.as_deref(), t, seq, p)
    })
}

// --- hook file ----------------------------------------------------------------------------------

/// The shell command of the hook for `event` and the binary at `exe`.
pub fn hook_command(exe: &Path, event: &str, channel: Channel) -> String {
    let quoted = exe.display().to_string().replace('\'', r"'\''");
    format!(
        "'{quoted}' hook copilot {event} {}",
        crate::claude::marker(channel)
    )
}

/// `<home>/.copilot/hooks/<file_name(channel)>`.
pub fn default_hook_path(home: &Path, channel: Channel) -> PathBuf {
    home.join(".copilot").join("hooks").join(file_name(channel))
}

/// The hook file. Windows: Copilot CLI runs the `powershell` command there (the `bash` one
/// stays for Git Bash setups), with a longer timeout for the PowerShell start.
pub fn hook_file(exe: &Path, windows: bool, channel: Channel) -> Value {
    let mut hooks = Map::new();
    for event in EVENTS {
        let entry = if windows {
            json!({
                "type": "command",
                "bash": hook_command(exe, event, channel),
                "powershell": crate::claude::powershell_command(exe, &format!("copilot {event}"), channel),
                "timeoutSec": crate::claude::WINDOWS_HOOK_TIMEOUT_SECS
            })
        } else {
            json!({
                "type": "command",
                "bash": hook_command(exe, event, channel),
                "timeoutSec": HOOK_TIMEOUT_SECS
            })
        };
        hooks.insert(event.to_owned(), json!([entry]));
    }
    json!({"version": 1, "hooks": hooks})
}

fn read_ours(path: &Path, channel: Channel) -> Result<Option<Value>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) if text.contains(crate::claude::marker(channel)) => {
            Ok(serde_json::from_str(&text).ok())
        }
        Ok(_) => Err(format!(
            "{} exists and is not ours; left untouched",
            path.display()
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

/// Writes the hook file for every event, replacing an earlier one of ours. A file at that path
/// that does not carry our marker is left alone. Idempotent.
pub fn install(
    path: &Path,
    exe: &Path,
    channel: Channel,
    _cli: Option<crate::claude::Version>,
) -> Result<(), String> {
    read_ours(path, channel)?;
    let err = |e: std::io::Error| format!("cannot write {}: {e}", path.display());
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(err)?;
    let tmp = dir.join(format!(
        ".{}.poimen-{}",
        file_name(channel),
        std::process::id()
    ));
    let mut text = serde_json::to_string_pretty(&hook_file(exe, cfg!(windows), channel))
        .map_err(|e| e.to_string())?;
    text.push('\n');
    std::fs::write(&tmp, text).map_err(err)?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        err(e)
    })
}

/// Removes our hook file. Returns whether it existed; a file that is not ours stays.
pub fn uninstall(path: &Path, channel: Channel) -> Result<bool, String> {
    if read_ours(path, channel)?.is_none() && !path.exists() {
        return Ok(false);
    }
    std::fs::remove_file(path).map_err(|e| format!("cannot remove {}: {e}", path.display()))?;
    Ok(true)
}

/// The events of [`EVENTS`] that our hook file registers with a binary that is present (see
/// [`crate::claude::binary_present`]).
pub fn status(
    path: &Path,
    channel: Channel,
    _cli: Option<crate::claude::Version>,
) -> Result<crate::claude::HookStatus, String> {
    let file = read_ours(path, channel)?;
    let installed = EVENTS
        .into_iter()
        .filter(|event| {
            file.as_ref()
                .and_then(|f| f.get("hooks")?.get(*event)?.as_array())
                .is_some_and(|entries| {
                    entries.iter().any(|h| {
                        ["bash", "powershell"].iter().any(|shell| {
                            h.get(*shell).and_then(Value::as_str).is_some_and(|c| {
                                c.contains(crate::claude::marker(channel))
                                    && crate::claude::binary_present(c)
                            })
                        })
                    })
                })
        })
        .collect();
    Ok(crate::claude::HookStatus::new(installed, &EVENTS))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn install(p: &Path, e: &Path, c: Channel) -> Result<(), String> {
        super::install(p, e, c, None)
    }

    fn status(p: &Path, c: Channel) -> Result<Vec<&'static str>, String> {
        super::status(p, c, None).map(|s| s.installed)
    }

    fn st(hint: Option<&str>, p: Value) -> Option<AgentStatus> {
        map_hook(hint, &p).map(|r| r.status)
    }

    // camelCase style: no event name in the payload, the registered event is the hint.
    #[test]
    fn camel_case_payloads_map_by_the_registered_event() {
        let start = json!({"sessionId": "s1", "timestamp": 1, "cwd": "/w", "source": "new"});
        let r = map_hook(Some("sessionStart"), &start).unwrap();
        assert_eq!(
            (r.status, r.session_id.as_deref()),
            (AgentStatus::Idle, Some("s1"))
        );
        let prompt = json!({"sessionId": "s1", "prompt": "fix it"});
        assert_eq!(
            st(Some("userPromptSubmitted"), prompt),
            Some(AgentStatus::Working)
        );
        let tool = json!({"sessionId": "s1", "toolName": "bash", "toolResult": {}});
        assert_eq!(st(Some("postToolUse"), tool), Some(AgentStatus::Working));
        let stop = json!({"sessionId": "s1", "stopReason": "end_turn"});
        assert_eq!(st(Some("agentStop"), stop), Some(AgentStatus::Done));
        let end = json!({"sessionId": "s1", "reason": "user_exit"});
        assert_eq!(st(Some("sessionEnd"), end), Some(AgentStatus::Gone));
    }

    // PascalCase style: event name and snake_case fields in the payload.
    #[test]
    fn pascal_case_payloads_map_by_their_own_event_name() {
        let ev = |name: &str| json!({"hook_event_name": name, "session_id": "s2", "cwd": "/w"});
        let r = map_hook(None, &ev("SessionStart")).unwrap();
        assert_eq!(
            (r.status, r.session_id.as_deref()),
            (AgentStatus::Idle, Some("s2"))
        );
        assert_eq!(st(None, ev("UserPromptSubmit")), Some(AgentStatus::Working));
        assert_eq!(st(None, ev("PostToolUse")), Some(AgentStatus::Working));
        assert_eq!(st(None, ev("Stop")), Some(AgentStatus::Done));
        assert_eq!(st(None, ev("SessionEnd")), Some(AgentStatus::Gone));
        // The payload's name wins over the hint.
        assert_eq!(
            st(Some("sessionStart"), ev("SessionEnd")),
            Some(AgentStatus::Gone)
        );
    }

    #[test]
    fn a_permission_notification_carries_its_cleaned_text() {
        let fixture: Value =
            serde_json::from_str(include_str!("../fixtures/copilot-notification.json")).unwrap();
        let r = map_hook(Some("notification"), &fixture).unwrap();
        assert_eq!(r.status, AgentStatus::Blocked);
        assert_eq!(
            r.message.as_deref(),
            Some("Copilot wants to run: rm -rf build [0m Allow?")
        );
        let mut long = fixture.clone();
        long["message"] = json!("y".repeat(301));
        assert_eq!(
            map_hook(Some("notification"), &long)
                .unwrap()
                .message
                .unwrap()
                .chars()
                .count(),
            300
        );
        let stop = json!({"sessionId": "s", "message": "x"});
        assert_eq!(map_hook(Some("agentStop"), &stop).unwrap().message, None);
        let request = request_for(Some("notification"), "t1", 1, &fixture).unwrap();
        assert_eq!(request.message, r.message);
    }

    #[test]
    fn only_a_permission_notification_blocks_in_both_styles() {
        let camel = json!({"sessionId": "s", "message": "Permission needed", "title": "Permission needed", "notificationType": "permission_prompt"});
        assert_eq!(st(Some("notification"), camel), Some(AgentStatus::Blocked));
        let pascal = json!({"hook_event_name": "Notification", "session_id": "s", "notification_type": "permission_prompt"});
        assert_eq!(st(None, pascal), Some(AgentStatus::Blocked));
        let other = json!({"sessionId": "s", "notificationType": "agent_idle"});
        assert_eq!(st(Some("notification"), other), None);
        assert_eq!(st(Some("notification"), json!({"sessionId": "s"})), None);
    }

    #[test]
    fn subagent_unknown_and_malformed_payloads_are_ignored() {
        let sub = json!({"sessionId": "s", "agentId": "a1"});
        assert_eq!(st(Some("postToolUse"), sub), None);
        let sub = json!({"hook_event_name": "PostToolUse", "agent_id": "a1"});
        assert_eq!(st(None, sub), None);
        assert_eq!(st(Some("preToolUse"), json!({"sessionId": "s"})), None);
        assert_eq!(st(Some("subagentStop"), json!({"sessionId": "s"})), None);
        assert_eq!(st(None, json!({"sessionId": "s"})), None);
        assert_eq!(st(Some("agentStop"), json!("nope")), None);
        let r = map_hook(Some("agentStop"), &json!({})).unwrap();
        assert_eq!(r.session_id, None);
    }

    #[test]
    fn the_request_names_copilot_and_the_terminal() {
        let r = request_for(Some("agentStop"), "t4", 9, &json!({"sessionId": "s1"})).unwrap();
        assert_eq!(
            serde_json::to_value(r).unwrap(),
            json!({"terminal_id":"t4","seq":9,"status":"done","agent":"copilot","session_id":"s1"})
        );
        assert!(request_for(Some("preToolUse"), "t4", 9, &json!({})).is_none());
    }

    #[test]
    fn the_hook_survives_garbage_and_a_missing_server() {
        let env = |terminal_id: Option<&str>, in_poimen| HookEnv {
            terminal_id: terminal_id.map(str::to_owned),
            in_poimen,
            foreign: false,
            socket: PathBuf::from("/nonexistent/poimen/s.sock"),
            log: None,
        };
        let failed = |o: Outcome| matches!(o, Outcome::Failed(_));
        assert_eq!(
            run_hook(std::io::empty(), Some("stop".into()), &env(None, false)),
            Outcome::Outside
        );
        assert!(failed(run_hook(
            std::io::Cursor::new(b"not json".to_vec()),
            Some("agentStop".into()),
            &env(Some("t1"), true),
        )));
        assert!(failed(run_hook(
            std::io::Cursor::new(br#"{"sessionId":"x"}"#.to_vec()),
            Some("agentStop".into()),
            &env(Some("t1"), true),
        )));
        assert_eq!(
            run_hook(
                std::io::Cursor::new(br#"{"sessionId":"x"}"#.to_vec()),
                Some("preToolUse".into()),
                &env(Some("t1"), true),
            ),
            Outcome::Ignored
        );
    }

    /// A test directory (kept by the guard) and the stable settings file in it.
    fn temp(name: &str) -> (crate::test_dir::TestDir, PathBuf) {
        let dir = crate::test_dir::TestDir::new(name);
        let path = dir.join(file_name(Channel::Stable));
        (dir, path)
    }

    #[test]
    fn install_writes_one_entry_per_event_and_is_idempotent() {
        let (_dir, path) = temp("install");
        let exe = path.with_file_name("poimen-server");
        std::fs::write(&exe, "").unwrap();
        install(&path, Path::new("/opt/poimen-server"), Channel::Stable).unwrap();
        assert!(
            status(&path, Channel::Stable).unwrap().is_empty(),
            "no binary at /opt"
        );
        let first = std::fs::read_to_string(&path).unwrap();
        let file: Value = serde_json::from_str(&first).unwrap();
        assert_eq!(file["version"], 1);
        if !cfg!(windows) {
            assert_eq!(
                file["hooks"]["agentStop"][0],
                json!({"type": "command", "bash": "'/opt/poimen-server' hook copilot agentStop # poimen-agent-hook", "timeoutSec": 2})
            );
        }
        assert_eq!(
            file,
            hook_file(
                Path::new("/opt/poimen-server"),
                cfg!(windows),
                Channel::Stable
            )
        );
        install(&path, &exe, Channel::Stable).unwrap();
        assert_eq!(status(&path, Channel::Stable).unwrap(), EVENTS.to_vec());
        std::fs::remove_file(&exe).unwrap();
        assert!(
            status(&path, Channel::Stable).unwrap().is_empty(),
            "a binary that is gone"
        );
        install(&path, Path::new("/opt/poimen-server"), Channel::Stable).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), first);
        install(&path, Path::new("/b/it's/poimen-server"), Channel::Stable).unwrap();
        let moved = std::fs::read_to_string(&path).unwrap();
        assert!(moved.contains(r"'/b/it'\\''s/poimen-server' hook copilot sessionEnd"));
    }

    #[test]
    fn the_windows_file_adds_a_powershell_command() {
        let exe = Path::new(r"C:\P\it's\poimen-server.exe");
        let file = hook_file(exe, true, Channel::Stable);
        assert_eq!(
            file["hooks"]["agentStop"][0],
            json!({
                "type": "command",
                "bash": r"'C:\P\it'\''s\poimen-server.exe' hook copilot agentStop # poimen-agent-hook",
                "powershell": r"& 'C:\P\it''s\poimen-server.exe' hook copilot agentStop # poimen-agent-hook",
                "timeoutSec": 5
            })
        );
        assert!(
            hook_file(exe, false, Channel::Stable)["hooks"]["agentStop"][0]
                .get("powershell")
                .is_none()
        );
    }

    #[test]
    fn status_finds_our_marker_in_a_powershell_only_entry() {
        let (_dir, path) = temp("ps-only");
        let exe = path.with_file_name("poimen-server.exe");
        std::fs::write(&exe, "").unwrap();
        let file = json!({"version": 1, "hooks": {"agentStop": [{"type": "command",
            "powershell": crate::claude::powershell_command(&exe, "copilot agentStop", Channel::Stable)}]}});
        std::fs::write(&path, file.to_string()).unwrap();
        assert_eq!(status(&path, Channel::Stable).unwrap(), vec!["agentStop"]);
        let gone = json!({"version": 1, "hooks": {"agentStop": [{"type": "command",
            "powershell": "& 'C:\\gone.exe' hook copilot agentStop # poimen-agent-hook"}]}});
        std::fs::write(&path, gone.to_string()).unwrap();
        assert!(status(&path, Channel::Stable).unwrap().is_empty());
    }

    #[test]
    fn uninstall_removes_only_our_file() {
        let (_dir, path) = temp("uninstall");
        assert!(!uninstall(&path, Channel::Stable).unwrap());
        assert!(status(&path, Channel::Stable).unwrap().is_empty());
        install(&path, Path::new("/x/poimen-server"), Channel::Stable).unwrap();
        assert!(uninstall(&path, Channel::Stable).unwrap());
        assert!(!path.exists());
        assert!(!uninstall(&path, Channel::Stable).unwrap());
    }

    #[test]
    fn stable_and_rc_have_their_own_hook_files() {
        let home = Path::new("/h");
        assert_eq!(
            default_hook_path(home, Channel::Stable),
            home.join(".copilot/hooks/poimen-agent-state.json")
        );
        assert_eq!(
            default_hook_path(home, Channel::Rc),
            home.join(".copilot/hooks/poimen-rc-agent-state.json")
        );
        let (_stable_dir, stable) = temp("channels");
        let rc = stable.with_file_name(file_name(Channel::Rc));
        let exe = stable.with_file_name("poimen-server-rc");
        std::fs::write(&exe, "").unwrap();
        install(&stable, Path::new("/x/poimen-server"), Channel::Stable).unwrap();
        install(&rc, &exe, Channel::Rc).unwrap();
        assert!(
            std::fs::read_to_string(&rc)
                .unwrap()
                .contains("hook copilot agentStop # poimen-rc-agent-hook")
        );
        assert_eq!(status(&rc, Channel::Rc).unwrap(), EVENTS.to_vec());
        // The rc file is not one of the stable installer's (and the other way round).
        assert!(status(&rc, Channel::Stable).is_err());
        assert!(uninstall(&stable, Channel::Rc).is_err());
        assert!(uninstall(&rc, Channel::Rc).unwrap());
        assert!(stable.exists());
    }

    #[test]
    fn a_foreign_file_at_the_path_is_refused_and_left_untouched() {
        let (_dir, path) = temp("foreign");
        let theirs = r#"{"version":1,"hooks":{}}"#;
        std::fs::write(&path, theirs).unwrap();
        assert!(install(&path, Path::new("/x/p"), Channel::Stable).is_err());
        assert!(uninstall(&path, Channel::Stable).is_err());
        assert!(status(&path, Channel::Stable).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), theirs);
    }

    #[test]
    fn permission_requests_errors_and_failed_tools_map_in_both_styles() {
        let camel =
            json!({"sessionId": "s", "toolName": "bash", "toolInput": {"command": "ls -la"}});
        let r = map_hook(Some("permissionRequest"), &camel).unwrap();
        assert_eq!(r.status, AgentStatus::Blocked);
        assert_eq!(r.message.as_deref(), Some("bash: ls -la"));
        assert!(r.fallback_message);
        // Copilot CLI's dialog is not one poimen answers (#1989): the phone shows only the wait.
        assert_eq!(r.question, None);
        let request = request_for(Some("permissionRequest"), "t1", 1, &camel).unwrap();
        assert_eq!(request.question, None);
        // `toolArgs` as the JSON string Copilot CLI sends.
        let args =
            json!({"sessionId": "s", "toolName": "bash", "toolArgs": "{\"command\":\"pwd\"}"});
        assert_eq!(
            map_hook(Some("permissionRequest"), &args)
                .unwrap()
                .message
                .as_deref(),
            Some("bash: pwd")
        );
        let pascal = json!({"hook_event_name": "PermissionRequest", "session_id": "s", "tool_name": "Bash", "tool_input": {"command": "ls"}});
        assert_eq!(
            map_hook(None, &pascal).unwrap().message.as_deref(),
            Some("Bash: ls")
        );
        assert_eq!(
            st(Some("errorOccurred"), json!({"sessionId": "s"})),
            Some(AgentStatus::Error)
        );
        assert_eq!(
            st(
                None,
                json!({"hook_event_name": "ErrorOccurred", "session_id": "s"})
            ),
            Some(AgentStatus::Error)
        );
        assert_eq!(
            st(Some("postToolUseFailure"), json!({"sessionId": "s"})),
            Some(AgentStatus::Working)
        );
        assert_eq!(
            st(None, json!({"hook_event_name": "PostToolUseFailure"})),
            Some(AgentStatus::Working)
        );
        for event in ["permissionRequest", "errorOccurred", "postToolUseFailure"] {
            assert_eq!(
                st(Some(event), json!({"sessionId": "s", "agentId": "a"})),
                None
            );
        }
        // The text of a notification is not a stand-in.
        let n = json!({"sessionId": "s", "notificationType": "permission_prompt", "message": "m"});
        assert!(!map_hook(Some("notification"), &n).unwrap().fallback_message);
    }

    #[test]
    fn the_hook_file_registers_the_new_events_and_uninstall_removes_the_file() {
        let (_dir, path) = temp("new-events");
        let exe = path.with_file_name("poimen-server");
        std::fs::write(&exe, "").unwrap();
        install(&path, &exe, Channel::Stable).unwrap();
        let s = super::status(&path, Channel::Stable, None).unwrap();
        assert!(s.missing.is_empty());
        for event in ["permissionRequest", "errorOccurred", "postToolUseFailure"] {
            assert!(s.installed.contains(&event), "{event}");
        }
        // A file from before has the six: the new ones are missing (Repair).
        let mut old: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        for event in ["permissionRequest", "errorOccurred", "postToolUseFailure"] {
            old["hooks"].as_object_mut().unwrap().remove(event);
        }
        std::fs::write(&path, old.to_string()).unwrap();
        let s = super::status(&path, Channel::Stable, None).unwrap();
        assert_eq!(
            s.missing,
            ["permissionRequest", "errorOccurred", "postToolUseFailure"]
        );
        assert!(uninstall(&path, Channel::Stable).unwrap());
        assert!(!path.exists());
    }
}
