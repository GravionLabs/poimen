//! The pane, tab and terminal stream commands.

use tauri::State;
use tauri::ipc::{Channel, InvokeResponseBody};

use crate::backend::{self, Mode, SplitDirection, StreamRequest};
use crate::space_create::qualify_like;
use crate::{Shared, SharedMachines, machines, on_routed};

/// Splits a pane; returns the new pane id. The change also arrives as events.
#[tauri::command]
pub(crate) async fn pane_split(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    target: String,
    direction: SplitDirection,
    cwd: Option<String>,
) -> Result<Option<String>, String> {
    let origin = target.clone();
    let created = on_routed(backend.inner(), machines.inner(), &target, move |b, id| {
        b.split(id, direction, cwd.as_deref(), None)
    })
    .await?;
    Ok(created.map(|id| qualify_like(&origin, id)))
}

/// Closes a pane. The UI confirms first; the backend ends the pane's process.
#[tauri::command]
pub(crate) async fn pane_close(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    terminal_id: String,
) -> Result<(), String> {
    on_routed(backend.inner(), machines.inner(), &terminal_id, |b, id| {
        b.close_terminal(id)
    })
    .await
}

/// Restarts a terminal on the bundled PTY host: a new terminal with the same directory, program
/// and place; the old process ends. The UI confirms first. Returns the new pane id.
#[tauri::command]
pub(crate) async fn pane_restart(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    terminal_id: String,
) -> Result<Option<String>, String> {
    let created = on_routed(backend.inner(), machines.inner(), &terminal_id, |b, id| {
        b.restart_terminal(id)
    })
    .await?;
    Ok(created.map(|id| qualify_like(&terminal_id, id)))
}

/// Closes a tab with all its terminals (`tab.close` on the poimen backend). The UI confirms first.
#[tauri::command]
pub(crate) async fn tab_close(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    tab_id: String,
) -> Result<(), String> {
    on_routed(backend.inner(), machines.inner(), &tab_id, |b, id| {
        b.close_tab(id)
    })
    .await
}

/// Renames a tab (`tab.rename` on the poimen backend); a blank name is rejected.
#[tauri::command]
pub(crate) async fn tab_rename(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    tab_id: String,
    name: String,
) -> Result<(), String> {
    let name = name.trim().to_owned();
    if name.is_empty() {
        return Err("The name of a tab cannot be empty.".into());
    }
    on_routed(backend.inner(), machines.inner(), &tab_id, move |b, id| {
        b.rename_tab(id, &name)
    })
    .await
}

/// Sets the ratio of a split of a tab (`tab.resize_split` on the poimen backend).
#[tauri::command]
pub(crate) async fn tab_resize_split(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    tab_id: String,
    split_id: String,
    ratio: f64,
) -> Result<(), String> {
    on_routed(backend.inner(), machines.inner(), &tab_id, move |b, id| {
        b.resize_split(id, &split_id, ratio)
    })
    .await
}

/// Focuses a pane of a tab for every client (`tab.focus` on the poimen backend).
#[tauri::command]
pub(crate) async fn tab_focus(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    tab_id: String,
    terminal_id: String,
) -> Result<(), String> {
    // The terminal is of the tab's machine: its own id is what the machine's server knows.
    let terminal = machines::split_id(&terminal_id).1.to_owned();
    on_routed(backend.inner(), machines.inner(), &tab_id, move |b, id| {
        b.focus_tab(id, &terminal)
    })
    .await
}

/// Opens a new terminal in a workspace as a new tab; returns its pane id.
#[tauri::command]
pub(crate) async fn terminal_create(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    space_id: String,
    cwd: Option<String>,
) -> Result<Option<String>, String> {
    let created = on_routed(
        backend.inner(),
        machines.inner(),
        &space_id,
        move |b, id| b.create_terminal(id, cwd.as_deref()),
    )
    .await?;
    Ok(created.map(|id| qualify_like(&space_id, id)))
}

/// What goes over the channel of a stream for one record. The PTY bytes (snapshot and
/// output) are sent raw, which the webview receives as an `ArrayBuffer`; the other records are JSON.
pub(crate) fn channel_messages(record: &backend::StreamRecord) -> Vec<InvokeResponseBody> {
    use backend::StreamRecord;
    let json = |record: &StreamRecord| {
        InvokeResponseBody::Json(serde_json::to_string(record).unwrap_or_default())
    };
    let decode = |bytes: &str| {
        poimen_client::protocol::decode_bytes(bytes).unwrap_or_else(|err| {
            eprintln!("poimen: dropped terminal output that is not valid base64: {err}");
            Vec::new()
        })
    };
    match record {
        StreamRecord::Output { bytes } => {
            vec![InvokeResponseBody::Raw(decode(bytes))]
        }
        // The reset announces the size and clears the screen; the snapshot follows as raw bytes.
        StreamRecord::Reset { cols, rows, bytes } => {
            let mut messages = vec![json(&StreamRecord::Reset {
                cols: *cols,
                rows: *rows,
                bytes: String::new(),
            })];
            let snapshot = decode(bytes);
            if !snapshot.is_empty() {
                messages.push(InvokeResponseBody::Raw(snapshot));
            }
            messages
        }
        other => vec![json(other)],
    }
}

/// Opens a terminal stream; its records go through `on_record`, a channel of this stream (no
/// global event, so no record is lost or mixed up before the view has its id). The result says
/// the stream id (the stream carries raw PTY bytes).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) fn open_terminal(
    backend: State<'_, Shared>,
    mode: Mode,
    target: String,
    takeover: bool,
    machine: Option<String>,
    on_record: Channel<InvokeResponseBody>,
    machines: State<'_, SharedMachines>,
    remote: State<'_, std::sync::Arc<machines::RemoteStreams>>,
) -> Result<backend::OpenedStream, String> {
    // A terminal of a machine opens over that machine's backend (never started by poimen).
    let backend: Shared = match &machine {
        Some(name) => machines.backend(name)?,
        None => backend.inner().clone(),
    };
    let request = StreamRequest {
        mode,
        target: &target,
        takeover,
    };
    let opened = backend.open_stream(
        request,
        Box::new(move |_, record| {
            for message in channel_messages(&record) {
                let _ = on_record.send(message);
            }
        }),
    )?;
    if machine.is_none() {
        return Ok(opened);
    }
    Ok(backend::OpenedStream {
        id: remote.add(backend, opened.id),
    })
}

/// The backend and stream id a stream command works on: a machine's stream by its mapped id, else
/// the local backend.
pub(crate) fn stream_of(
    backend: &Shared,
    remote: &machines::RemoteStreams,
    id: u32,
) -> (Shared, u32) {
    if id >= machines::REMOTE_STREAM_BASE
        && let Some(found) = remote.get(id)
    {
        return found;
    }
    (backend.clone(), id)
}

#[tauri::command]
pub(crate) fn close_terminal(
    backend: State<'_, Shared>,
    remote: State<'_, std::sync::Arc<machines::RemoteStreams>>,
    id: u32,
) {
    let (backend, id) = if id >= machines::REMOTE_STREAM_BASE {
        remote
            .remove(id)
            .unwrap_or_else(|| (backend.inner().clone(), id))
    } else {
        (backend.inner().clone(), id)
    };
    backend.close_stream(id);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{Backend, StreamRecord};
    use crate::backend_fake::FakeBackend;
    use serde_json::json;

    #[test]
    fn a_fake_stream_delivers_neutral_records() {
        let fake = FakeBackend::default();
        fake.records.lock().unwrap().push(StreamRecord::Output {
            bytes: "AA==".into(),
        });
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = seen.clone();
        let backend: &dyn Backend = &fake;
        let opened = backend
            .open_stream(
                StreamRequest {
                    mode: Mode::Observe,
                    target: "w1:p1",
                    takeover: false,
                },
                Box::new(move |_, record| sink.lock().unwrap().push(record)),
            )
            .unwrap();
        assert_eq!(opened.id, 1);
        assert_eq!(
            *seen.lock().unwrap(),
            [StreamRecord::Output {
                bytes: "AA==".into()
            }]
        );
    }

    fn raw(body: &InvokeResponseBody) -> Option<&[u8]> {
        match body {
            InvokeResponseBody::Raw(bytes) => Some(bytes),
            InvokeResponseBody::Json(_) => None,
        }
    }

    fn text(body: &InvokeResponseBody) -> Option<&str> {
        match body {
            InvokeResponseBody::Json(text) => Some(text),
            InvokeResponseBody::Raw(_) => None,
        }
    }

    #[test]
    fn emulated_output_goes_over_the_channel_as_raw_bytes() {
        let messages = channel_messages(&StreamRecord::Output {
            bytes: "aGk=".into(),
        });
        assert_eq!(messages.len(), 1);
        assert_eq!(raw(&messages[0]), Some(&b"hi"[..]));
    }

    #[test]
    fn an_emulated_snapshot_is_a_json_reset_without_bytes_then_raw_bytes() {
        let record = StreamRecord::Reset {
            cols: 90,
            rows: 30,
            bytes: "aGk=".into(),
        };
        let messages = channel_messages(&record);
        assert_eq!(messages.len(), 2);
        let head: serde_json::Value = serde_json::from_str(text(&messages[0]).unwrap()).unwrap();
        assert_eq!(
            head,
            json!({"type": "reset", "cols": 90, "rows": 30, "bytes": ""})
        );
        assert_eq!(raw(&messages[1]), Some(&b"hi"[..]));
    }

    #[test]
    fn an_empty_snapshot_sends_only_the_reset() {
        let record = StreamRecord::Reset {
            cols: 80,
            rows: 24,
            bytes: String::new(),
        };
        assert_eq!(channel_messages(&record).len(), 1);
    }

    #[test]
    fn other_records_are_json() {
        let closed = StreamRecord::Closed {
            reason: "x".into(),
            exit_code: None,
            code: Some(backend::CloseCode::Exited),
        };
        let messages = channel_messages(&closed);
        let value: serde_json::Value = serde_json::from_str(text(&messages[0]).unwrap()).unwrap();
        assert_eq!(value["code"], "exited");
    }
}
