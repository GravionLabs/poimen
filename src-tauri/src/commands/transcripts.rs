//! The transcript commands: subagent and token watches of an agent pane.

use serde_json::json;
use tauri::{AppHandle, Emitter, State};

use poimen_core::{copilot, transcripts};

use crate::watches::{FollowHandle, SubagentWatch, TokenWatch};
use crate::{
    Shared, SharedMachines, agent_session, home_dir, machines, on_routed, remote_transcripts,
};

/// Starts following the subagent transcripts of the Claude Code or GitHub Copilot CLI agent in
/// `terminal_id` (replacing the previous watch); updates arrive as `subagents` events. `false` when the
/// pane has no such session or its transcript is not found; nothing is watched then. Read-only.
/// `main_entries` (off when absent) adds the messages of the main agent.
#[tauri::command]
pub(crate) async fn subagents_watch(
    app: AppHandle,
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    watch: State<'_, SubagentWatch>,
    key: String,
    terminal_id: String,
    main_entries: Option<bool>,
) -> Result<bool, String> {
    let main_entries = main_entries.unwrap_or(false);
    let generation = watch.0.lock().map_err(|e| e.to_string())?.begin(&key);
    // The transcript files of a machine's agent are on that machine: its server reads them
    // (#698). A remote pane is never looked up in the local `~/.claude` or `~/.copilot` (#693).
    if machines::split_id(&terminal_id).0.is_some() {
        let routed = machines.route_connected(backend.inner(), &terminal_id)?;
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
    let session = on_routed(backend.inner(), machines.inner(), &terminal_id, |b, id| {
        b.agent_session(id)
    })
    .await?;
    let found = session.and_then(|s| {
        let home = home_dir()?;
        let dir = match s.agent {
            agent_session::TranscriptAgent::Claude => transcripts::locate_project_dir(
                &transcripts::projects_root(&home),
                &s.cwd,
                &s.session,
            )?,
            agent_session::TranscriptAgent::Copilot => {
                copilot::locate_session_dir(&copilot::sessions_root(&home), &s.session)?
            }
        };
        Some((s.agent, dir, s.session))
    });
    let Some((agent, dir, session)) = found else {
        let mut watches = watch.0.lock().map_err(|e| e.to_string())?;
        watches.store(&key, generation, None);
        return Ok(false);
    };
    let (id, follower) = (session.clone(), key.clone());
    let emit = move |update| {
        let event = json!({ "key": follower, "session": id, "update": update });
        let _ = app.emit("subagents", event);
    };
    let handle = match agent {
        agent_session::TranscriptAgent::Claude => {
            Box::new(transcripts::watch_with(&dir, &session, main_entries, emit)?) as FollowHandle
        }
        agent_session::TranscriptAgent::Copilot => {
            Box::new(copilot::watch_with(&dir, main_entries, emit)?) as FollowHandle
        }
    };
    let mut watches = watch.0.lock().map_err(|e| e.to_string())?;
    // A stale handle is dropped here, which stops its watcher; so is one whose key was unwatched.
    Ok(watches.store(&key, generation, Some(handle)))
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
    let handle = session.and_then(|s| {
        let home = home_dir()?;
        match s.agent {
            agent_session::TranscriptAgent::Claude => {
                let dir = transcripts::locate_project_dir(
                    &transcripts::projects_root(&home),
                    &s.cwd,
                    &s.session,
                )?;
                transcripts::watch_claude_usage(&dir, &s.session, emit_for)
                    .ok()
                    .map(|h| Box::new(h) as FollowHandle)
            }
            agent_session::TranscriptAgent::Copilot => {
                let dir = copilot::locate_session_dir(&copilot::sessions_root(&home), &s.session)?;
                copilot::watch_usage(&dir, emit_for)
                    .ok()
                    .map(|h| Box::new(h) as FollowHandle)
            }
        }
    });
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
