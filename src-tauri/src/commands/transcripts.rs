//! The transcript commands: subagent and token watches of an agent pane.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, State};

use poimen_core::{codex, copilot, transcripts};

use crate::agent_session::{AgentSession, TranscriptAgent};
use crate::watches::{FollowHandle, SubagentWatch, TokenWatch};
use crate::{
    Shared, SharedMachines, agent_session, home_dir, machines, on_routed, remote_transcripts,
};

/// A session to follow without a terminal: the worker of a script's run (#1696). Local only.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct WatchSession {
    /// `claude`, `copilot` or `codex`.
    harness: String,
    id: String,
    #[serde(default)]
    cwd: String,
}

/// The transcript directory of `session` below `home`, for Codex CLI the session file itself;
/// `None` when there is none.
fn transcript_path(home: &Path, session: &AgentSession) -> Option<PathBuf> {
    match session.agent {
        TranscriptAgent::Claude => transcripts::locate_project_dir(
            &transcripts::projects_root(home),
            &session.cwd,
            &session.session,
        ),
        TranscriptAgent::Copilot => {
            copilot::locate_session_dir(&copilot::sessions_root(home), &session.session)
        }
        TranscriptAgent::Codex => codex::locate(&codex::sessions_root(home), &session.session),
    }
}

/// Watches the transcript of `session` below `home`; `None` when it has no transcript (yet).
fn follow_session(
    home: &Path,
    session: &AgentSession,
    main_entries: bool,
    emit: impl Fn(transcripts::Update) + Send + 'static,
) -> Result<Option<FollowHandle>, String> {
    let Some(path) = transcript_path(home, session) else {
        return Ok(None);
    };
    let handle = match session.agent {
        TranscriptAgent::Claude => Box::new(transcripts::watch_with(
            &path,
            &session.session,
            main_entries,
            emit,
        )?) as FollowHandle,
        TranscriptAgent::Copilot => {
            Box::new(copilot::watch_with(&path, main_entries, emit)?) as FollowHandle
        }
        TranscriptAgent::Codex => {
            Box::new(codex::watch_with(&path, main_entries, emit)?) as FollowHandle
        }
    };
    Ok(Some(handle))
}

/// Follows the token usage of `session` below `home`; `None` when it has no transcript (yet) or
/// it cannot be watched.
fn follow_usage(
    home: &Path,
    session: &AgentSession,
    emit: impl Fn(transcripts::Totals, Vec<transcripts::Sample>) + Send + 'static,
) -> Option<FollowHandle> {
    let path = transcript_path(home, session)?;
    match session.agent {
        TranscriptAgent::Claude => transcripts::watch_claude_usage(&path, &session.session, emit)
            .ok()
            .map(|h| Box::new(h) as FollowHandle),
        TranscriptAgent::Copilot => copilot::watch_usage(&path, emit)
            .ok()
            .map(|h| Box::new(h) as FollowHandle),
        TranscriptAgent::Codex => codex::watch_usage(&path, emit)
            .ok()
            .map(|h| Box::new(h) as FollowHandle),
    }
}

/// Starts following the subagent transcripts of the Claude Code, GitHub Copilot CLI or Codex CLI
/// (its main agent only) agent in
/// `terminal_id`, or of `session` when no terminal is given (replacing the previous watch of
/// `key`); updates arrive as `subagents` events. `false` when there is no such session or its
/// transcript is not found; nothing is watched then. Read-only. `main_entries` (off when absent)
/// adds the messages of the main agent.
// Tauri injects the first four; the rest is the request.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub(crate) async fn subagents_watch(
    app: AppHandle,
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    watch: State<'_, SubagentWatch>,
    key: String,
    terminal_id: Option<String>,
    session: Option<WatchSession>,
    main_entries: Option<bool>,
) -> Result<bool, String> {
    if terminal_id.is_some() == session.is_some() {
        return Err("give a terminal or a session".to_owned());
    }
    let main_entries = main_entries.unwrap_or(false);
    let generation = watch.0.lock().map_err(|e| e.to_string())?.begin(&key);
    // The transcript files of a machine's agent are on that machine: its server reads them
    // (#698). A remote pane is never looked up in the local `~/.claude`, `~/.copilot` or `~/.codex` (#693).
    if let Some(terminal_id) = terminal_id
        .as_deref()
        .filter(|id| machines::split_id(id).0.is_some())
    {
        let routed = machines.route_connected(backend.inner(), terminal_id)?;
        let (follower, key_for_poll) = (key.clone(), key.clone());
        let started = tauri::async_runtime::spawn_blocking(move || {
            remote_transcripts::start_with(
                routed.backend,
                &routed.id,
                &key_for_poll,
                main_entries,
                remote_transcripts::INTERVAL,
                move |session, update| {
                    let event = json!({ "key": follower, "session": session, "update": update });
                    let _ = app.emit("subagents", event);
                },
            )
        })
        .await
        .map_err(|e| e.to_string())??;
        let handle = match started {
            remote_transcripts::Started::Following(poller) => {
                Some(Box::new(poller) as FollowHandle)
            }
            remote_transcripts::Started::NotYet => None,
        };
        let following = handle.is_some();
        let mut watches = watch.0.lock().map_err(|e| e.to_string())?;
        return Ok(watches.store(&key, generation, handle) && following);
    }
    let found = match (terminal_id, session) {
        (Some(terminal_id), _) => {
            on_routed(backend.inner(), machines.inner(), &terminal_id, |b, id| {
                b.agent_session(id)
            })
            .await?
        }
        (None, session) => {
            session.and_then(|s| agent_session::session_of(Some(&s.harness), Some(&s.id), &s.cwd))
        }
    };
    let handle = match found.zip(home_dir()) {
        Some((found, home)) => {
            let (id, follower) = (found.session.clone(), key.clone());
            follow_session(&home, &found, main_entries, move |update| {
                let event = json!({ "key": follower, "session": id, "update": update });
                let _ = app.emit("subagents", event);
            })?
        }
        None => None,
    };
    let following = handle.is_some();
    let mut watches = watch.0.lock().map_err(|e| e.to_string())?;
    // A stale handle is dropped here, which stops its watcher; so is one whose key was unwatched.
    Ok(watches.store(&key, generation, handle) && following)
}

/// Follows the token usage of the agent in `terminal_id` (every local agent pane, one file watch
/// each, no polling; a pane of a machine through `agent.transcript`, #698). Totals arrive as
/// `tokens` events `{ terminal_id, totals }`. `false` when the pane has no transcript; an offline
/// machine is an error: no total. Read-only.
#[tauri::command]
pub(crate) async fn tokens_watch(
    app: AppHandle,
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    watch: State<'_, TokenWatch>,
    terminal_id: String,
) -> Result<bool, String> {
    let key = terminal_id.clone();
    let generation = watch.0.lock().map_err(|e| e.to_string())?.begin(&key);
    let emit_for = {
        let (app, id) = (app.clone(), terminal_id.clone());
        move |totals: transcripts::Totals, samples: Vec<transcripts::Sample>| {
            let _ = app.emit(
                "tokens",
                json!({ "terminal_id": id, "totals": totals, "samples": samples }),
            );
        }
    };
    if machines::split_id(&terminal_id).0.is_some() {
        let routed = machines.route_connected(backend.inner(), &terminal_id)?;
        let follower = format!("tokens:{terminal_id}");
        let sum = std::sync::Mutex::new(transcripts::UsageSum::default());
        let poller_key = follower.clone();
        let started = tauri::async_runtime::spawn_blocking(move || {
            remote_transcripts::start(
                routed.backend,
                &routed.id,
                &poller_key,
                remote_transcripts::INTERVAL,
                move |_, value| {
                    if let Ok(mut sum) = sum.lock()
                        && sum.apply_json(&value)
                    {
                        emit_for(sum.totals(), sum.samples());
                    }
                },
            )
        })
        .await
        .map_err(|e| e.to_string())??;
        let handle = match started {
            remote_transcripts::Started::Following(poller) => {
                Some(Box::new(poller) as FollowHandle)
            }
            remote_transcripts::Started::NotYet => None,
        };
        let following = handle.is_some();
        let mut watches = watch.0.lock().map_err(|e| e.to_string())?;
        return Ok(watches.store(&key, generation, handle) && following);
    }
    let session = on_routed(backend.inner(), machines.inner(), &terminal_id, |b, id| {
        b.agent_session(id)
    })
    .await?;
    let handle = session
        .zip(home_dir())
        .and_then(|(s, home)| follow_usage(&home, &s, emit_for));
    let following = handle.is_some();
    let mut watches = watch.0.lock().map_err(|e| e.to_string())?;
    Ok(watches.store(&key, generation, handle) && following)
}

/// Stops the usage follow of `terminal_id`.
#[tauri::command]
pub(crate) fn tokens_unwatch(watch: State<'_, TokenWatch>, terminal_id: String) {
    if let Ok(mut watches) = watch.0.lock() {
        watches.remove(&terminal_id);
    }
}

/// Stops the subagent watch of `key` and forgets the key.
#[tauri::command]
pub(crate) fn subagents_unwatch(watch: State<'_, SubagentWatch>, key: String) {
    if let Ok(mut watches) = watch.0.lock() {
        watches.remove(&key);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;

    fn session(json: &str) -> Option<AgentSession> {
        let s: WatchSession = serde_json::from_str(json).unwrap();
        agent_session::session_of(Some(&s.harness), Some(&s.id), &s.cwd)
    }

    #[test]
    fn a_session_without_a_terminal_is_watched_by_harness_id_and_cwd() {
        let home = tempfile::tempdir().unwrap();
        let found = session(r#"{"harness":"claude","id":"abc-1","cwd":"/w/repo"}"#).unwrap();
        assert!(
            follow_session(home.path(), &found, false, |_| {})
                .unwrap()
                .is_none()
        );
        let dir =
            transcripts::projects_root(home.path()).join(transcripts::project_dir_name("/w/repo"));
        std::fs::create_dir_all(&dir).unwrap();
        let line = r#"{"type":"assistant","uuid":"u1","timestamp":"2026-12-09T10:00:00Z","message":{"id":"m1","role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Skill","input":{"skill":"deliver"}}],"usage":{"input_tokens":1,"output_tokens":2}}}"#;
        std::fs::write(dir.join("abc-1.jsonl"), format!("{line}\n")).unwrap();
        let (sent, received) = mpsc::channel();
        let handle = follow_session(home.path(), &found, false, move |update| {
            let _ = sent.send(update);
        })
        .unwrap();
        assert!(handle.is_some());
        assert!(received.recv_timeout(Duration::from_secs(5)).is_ok());
    }

    #[test]
    fn a_session_that_is_no_plain_id_is_not_looked_up() {
        assert!(session(r#"{"harness":"claude","id":"../x","cwd":"/w"}"#).is_none());
        assert!(session(r#"{"harness":"gemini","id":"abc","cwd":"/w"}"#).is_none());
    }

    /// Writes a Codex CLI session file below `home`.
    fn codex_file(home: &Path, id: &str, text: &str) {
        let dir = codex::sessions_root(home).join("2026/12/24");
        std::fs::create_dir_all(&dir).unwrap();
        let name = format!("rollout-2026-12-24T08-15-02-{id}.jsonl");
        std::fs::write(dir.join(name), text).unwrap();
    }

    const CODEX_ID: &str = "019b5c2e-7a10-7c43-9d1e-5f0a6b7c8d90";
    const ROLLOUT: &str = include_str!("../../crates/poimen-core/fixtures/codex-rollout.jsonl");

    fn codex_session() -> AgentSession {
        agent_session::session_of(Some("codex"), Some(CODEX_ID), "").unwrap()
    }

    #[test]
    fn a_codex_session_is_followed_once_its_file_is_there() {
        let home = tempfile::tempdir().unwrap();
        let found = codex_session();
        assert!(
            follow_session(home.path(), &found, false, |_| {})
                .unwrap()
                .is_none()
        );
        assert!(follow_usage(home.path(), &found, |_, _| {}).is_none());
        codex_file(home.path(), CODEX_ID, ROLLOUT);
        let (sent, received) = mpsc::channel();
        let handle = follow_session(home.path(), &found, false, move |update| {
            let _ = sent.send(update);
        })
        .unwrap();
        assert!(handle.is_some());
        let update = received.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(matches!(update, transcripts::Update::Main { tools: 1, .. }));
    }

    #[test]
    fn the_token_watch_of_a_codex_session_sends_totals_and_samples() {
        let home = tempfile::tempdir().unwrap();
        codex_file(home.path(), CODEX_ID, ROLLOUT);
        let (sent, received) = mpsc::channel();
        let handle = follow_usage(home.path(), &codex_session(), move |totals, samples| {
            let _ = sent.send((totals, samples));
        });
        assert!(handle.is_some());
        let (totals, samples) = received.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(
            serde_json::to_value(totals).unwrap(),
            json!({"input": 200, "cache_read": 1000, "cache_creation": 0, "output": 80})
        );
        assert_eq!(samples.len(), 1);
    }

    #[test]
    fn a_codex_file_without_usage_sends_no_totals() {
        let home = tempfile::tempdir().unwrap();
        let text: String = ROLLOUT
            .lines()
            .filter(|l| !l.contains("\"token_usage_record\""))
            .map(|l| format!("{l}\n"))
            .collect();
        codex_file(home.path(), CODEX_ID, &text);
        let (sent, received) = mpsc::channel();
        let handle = follow_usage(home.path(), &codex_session(), move |totals, _| {
            let _ = sent.send(totals);
        });
        assert!(handle.is_some());
        // The first read happens on the watcher's thread; dropping the handle would end it.
        assert_eq!(
            received.recv_timeout(Duration::from_millis(500)).err(),
            Some(mpsc::RecvTimeoutError::Timeout)
        );
    }
}
