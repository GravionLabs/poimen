//! opencode integration (#1382): the hook that reports the agent state to the server, and the
//! installer that writes a plugin of our own into opencode's plugin directory.
//!
//! opencode has no command hooks and does not report through OSC 7501 (checked with opencode
//! 1.18.3), but it loads every JS file of `~/.config/opencode/plugins/`. Our file,
//! `poimen-agent-state.js` (`poimen-rc-agent-state.js` on rc), subscribes to the session events
//! and runs `poimen-server hook opencode` with a small JSON payload on stdin for each one it
//! forwards (`opencode_plugin.js`); [`map_hook`] maps it. Other plugins are never touched: the
//! installer owns only its file, found by its marker line. opencode's transcripts are not read.

use std::path::{Path, PathBuf};

use poimen_protocol::{AgentStatus, Channel, LimitsSpend, TerminalReportAgent};
use serde_json::Value;

use crate::claude::{HookStatus, Report, Version};
use crate::hook::{HookEnv, HookRequest, Outcome};

/// The one part the status names: the plugin file.
pub const PARTS: [&str; 1] = ["plugin"];
const TEMPLATE: &str = include_str!("opencode_plugin.js");

/// The first line of our plugin: `// poimen-agent-hook` (`// poimen-rc-agent-hook` on rc).
pub fn marker(channel: Channel) -> String {
    format!("// {}-agent-hook", channel.named("poimen"))
}

/// The plugin file of `channel` in `<home>/.config/opencode/plugins/` (opencode reads its global
/// config below `~/.config` on every platform).
pub fn default_plugin_path(home: &Path, channel: Channel) -> PathBuf {
    home.join(".config")
        .join("opencode")
        .join("plugins")
        .join(format!("{}-agent-state.js", channel.named("poimen")))
}

/// The plugin text that calls `exe`.
pub fn plugin(exe: &Path, channel: Channel) -> String {
    let exe = Value::String(exe.display().to_string()).to_string();
    TEMPLATE
        .replacen("// __MARKER__", &marker(channel), 1)
        .replacen("__EXE__", &exe, 1)
}

fn first_str<'a>(payload: &'a Value, key: &str) -> Option<&'a str> {
    payload
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

/// Maps a payload of the plugin to a report. The start of the plugin is idle and the exit of
/// opencode gone; a typed message (`chat.message`), a busy `session.status`, a compaction and an
/// answered or rejected permission or question are working; `permission.asked` and
/// `question.asked` blocked; `session.idle` and an idle `session.status` done (the turn
/// finished); `session.error` error, except an interrupt (`MessageAbortedError`). Events of a
/// subagent's session (`child`) only report a question and its answer, for the root session.
/// Everything else gives `None`.
pub fn map_hook(payload: &Value) -> Option<Report> {
    let event = first_str(payload, "event")?;
    let child = payload.get("child").and_then(Value::as_bool) == Some(true);
    let status = match event {
        "permission.asked" | "question.asked" => AgentStatus::Blocked,
        "permission.replied" | "question.replied" | "question.rejected" => AgentStatus::Working,
        _ if child => return None,
        "poimen.start" => AgentStatus::Idle,
        "poimen.exit" => AgentStatus::Gone,
        "chat.message" | "session.compacted" => AgentStatus::Working,
        "session.idle" => AgentStatus::Done,
        "session.status" => match first_str(payload, "status")? {
            "idle" => AgentStatus::Done,
            "busy" | "retry" => AgentStatus::Working,
            _ => return None,
        },
        "session.error" => match first_str(payload, "error") {
            Some("MessageAbortedError") => return None,
            _ => AgentStatus::Error,
        },
        _ => return None,
    };
    let message = match event {
        "permission.asked" => first_str(payload, "permission").map(|p| {
            let patterns: Vec<&str> = payload
                .get("patterns")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            if patterns.is_empty() {
                p.to_owned()
            } else {
                format!("{p}: {}", patterns.join(", "))
            }
        }),
        "question.asked" => first_str(payload, "question").map(str::to_owned),
        _ => None,
    }
    .and_then(|m| poimen_protocol::clean_message(&m));
    Some(Report {
        status,
        session_id: first_str(payload, "session_id").map(str::to_owned),
        model: None,
        model_only: false,
        message,
        fallback_message: false,
        question: None,
    })
}

/// The cost of a completed message (`message.completed`, #1809); `None` for any other payload.
fn spend(payload: &Value) -> Option<LimitsSpend> {
    if first_str(payload, "event")? != "message.completed" {
        return None;
    }
    Some(LimitsSpend {
        message_id: first_str(payload, "message_id")?.to_owned(),
        provider: first_str(payload, "provider")?.to_owned(),
        cost: payload.get("cost")?.as_f64().filter(|c| *c >= 0.0)?,
        completed_at: payload.get("completed_at")?.as_u64()?,
        terminal_id: None,
    })
}

/// The request for a payload in the terminal `terminal_id`: a status report or the cost of a message.
pub fn request_for(terminal_id: &str, seq: u64, payload: &Value) -> Option<HookRequest> {
    if let Some(mut spend) = spend(payload) {
        spend.terminal_id = Some(terminal_id.to_owned());
        return Some(HookRequest::Spend(spend));
    }
    let report = map_hook(payload)?;
    Some(HookRequest::Agent(TerminalReportAgent {
        terminal_id: terminal_id.to_owned(),
        seq,
        status: report.status,
        agent: Some("opencode".into()),
        session_id: report.session_id,
        model: None,
        message: report.message,
        message_fallback: false,
        question: None,
    }))
}

/// Runs the hook (see [`crate::hook::run`]).
pub fn run_hook(stdin: impl std::io::Read + Send + 'static, env: &HookEnv) -> Outcome {
    crate::hook::run(stdin, env, "hook opencode", request_for)
}

/// Whether a plugin text is ours for `channel`: its first line starts with the marker.
fn ours(text: &str, channel: Channel) -> bool {
    text.lines()
        .next()
        .is_some_and(|l| l.starts_with(&format!("{}:", marker(channel))))
}

fn read(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

/// Writes the plugin, replacing an older one of ours. A file of that name that is not ours is
/// refused and left alone; no other file of the directory is touched. Idempotent.
pub fn install(
    plugin_path: &Path,
    exe: &Path,
    channel: Channel,
    _cli: Option<Version>,
) -> Result<(), String> {
    let text = plugin(exe, channel);
    match read(plugin_path)? {
        Some(old) if old == text => return Ok(()),
        Some(old) if !ours(&old, channel) => {
            return Err(format!(
                "{} exists and was not written by poimen; move it away first",
                plugin_path.display()
            ));
        }
        _ => {}
    }
    let err = |e: std::io::Error| format!("cannot write {}: {e}", plugin_path.display());
    let dir = plugin_path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(err)?;
    // A temp name opencode does not load (not `.js`), renamed over the plugin.
    let tmp = dir.join(format!(".poimen-plugin-{}.tmp", std::process::id()));
    std::fs::write(&tmp, text).map_err(err)?;
    std::fs::rename(&tmp, plugin_path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        err(e)
    })
}

/// Removes the plugin when it is ours; `false` when there was none.
pub fn uninstall(plugin_path: &Path, channel: Channel) -> Result<bool, String> {
    match read(plugin_path)? {
        Some(text) if ours(&text, channel) => std::fs::remove_file(plugin_path)
            .map(|()| true)
            .map_err(|e| format!("cannot remove {}: {e}", plugin_path.display())),
        _ => Ok(false),
    }
}

/// `plugin` is installed when the file is the current plugin of `channel` and calls a binary
/// that exists; an older version of it or a moved binary counts as missing.
pub fn status(
    plugin_path: &Path,
    channel: Channel,
    _cli: Option<Version>,
) -> Result<HookStatus, String> {
    let installed = read(plugin_path)?
        .filter(|text| ours(text, channel))
        .and_then(|text| {
            let exe = called_exe(&text)?;
            (exe.is_file() && plugin(&exe, channel) == text).then_some(PARTS[0])
        });
    Ok(HookStatus::new(installed.into_iter().collect(), &PARTS))
}

/// The binary a plugin calls: the JSON string of its `const EXE = …;` line.
fn called_exe(text: &str) -> Option<PathBuf> {
    let line = text.lines().find_map(|l| l.strip_prefix("const EXE = "))?;
    let value: Value = serde_json::from_str(line.strip_suffix(';')?).ok()?;
    value.as_str().map(PathBuf::from)
}

#[cfg(test)]
#[path = "opencode_tests.rs"]
mod tests;
