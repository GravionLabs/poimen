//! The [`StreamBackend`] of the poimen-server backend: live streams and the events.

use super::*;
use crate::backend::StreamBackend;

impl StreamBackend for PoimenBackend {
    fn open_stream(
        &self,
        request: StreamRequest<'_>,
        on_record: OnRecord,
    ) -> Result<OpenedStream, String> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let opened = OpenedStream { id };
        let mode = match request.mode {
            Mode::Observe => AttachMode::Observe,
            Mode::Control => AttachMode::Control,
        };
        let mut attachment = match self.client.attach(request.target, mode, request.takeover) {
            Ok(attachment) => attachment,
            // Another client controls the terminal: the view falls back to observing.
            Err(ClientError::Server {
                code: ErrorCode::Conflict,
                ..
            }) => {
                on_record(id, controller_held());
                return Ok(opened);
            }
            Err(err) => return Err(text(err)),
        };
        let writer = attachment.writer().map_err(text)?;
        let stream = Arc::new(Stream {
            terminal_id: request.target.to_owned(),
            writer: Mutex::new(writer),
        });
        lock(&self.streams).insert(id, Arc::clone(&stream));
        streams::restore(self, &stream);
        let streams = Arc::clone(&self.streams);
        let info = attachment.info.clone();
        let controls = request.mode == Mode::Control;
        std::thread::spawn(move || {
            on_record(
                id,
                StreamRecord::Reset {
                    cols: info.cols,
                    rows: info.rows,
                    bytes: info.snapshot,
                },
            );
            if controls {
                on_record(id, StreamRecord::Controller { attached: true });
            }
            let last = loop {
                match attachment.next_record() {
                    Ok(event) => {
                        if let Some(record) = map_event(event) {
                            let record = history_ended(record, info.read_only);
                            if matches!(record, StreamRecord::Closed { .. }) {
                                break record;
                            }
                            on_record(id, record);
                        }
                    }
                    // The server went away (a restart, a crash): the terminal may live on in its
                    // host and come back with the next server (ADR 0009). (A stream closed by
                    // poimen ends here too, but its view no longer listens.)
                    Err(err) => break lost(&err),
                }
            };
            lock(&streams).remove(&id);
            on_record(id, last);
        });
        Ok(opened)
    }

    fn stream_input(&self, id: u32, text_: &str) -> Result<(), String> {
        let stream = self.stream(id)?;
        lock(&stream.writer).input(text_).map_err(text)
    }

    fn stream_resize(&self, id: u32, cols: u16, rows: u16) -> Result<(), String> {
        let stream = self.stream(id)?;
        lock(&stream.writer).resize(cols, rows).map_err(text)
    }

    /// Detaches; the terminal keeps running.
    fn close_stream(&self, id: u32) {
        if let Some(stream) = lock(&self.streams).remove(&id) {
            lock(&stream.writer).close();
        }
    }

    fn close_streams(&self) {
        for (_, stream) in lock(&self.streams).drain() {
            lock(&stream.writer).close();
        }
    }

    fn watch(&self, emit: &dyn Fn(&BackendEvent)) {
        let synthetic = |kind: &str, data: Value| BackendEvent {
            kind: kind.into(),
            data,
        };
        let mut connected = None;
        loop {
            match self
                .client
                .subscribe_with(poimen_client::protocol::EventsSubscribe {
                    client: Some(poimen_client::protocol::ClientInfo {
                        kind: poimen_client::protocol::ClientKind::App,
                        pid: std::process::id(),
                    }),
                    confirms: true,
                    ..Default::default()
                }) {
                Ok(events) => {
                    if connected != Some(true) {
                        emit(&synthetic("poimen.connected", Value::Null));
                    }
                    connected = Some(true);
                    // Something may have changed before the subscription was in place.
                    emit(&synthetic("poimen.resync", Value::Null));
                    for event in events {
                        match event {
                            Ok(event) => emit(&backend_event(&event)),
                            Err(err) => {
                                emit(&synthetic(
                                    "poimen.resync",
                                    json!({"reason": err.to_string()}),
                                ));
                                break;
                            }
                        }
                    }
                }
                Err(err) => {
                    if connected != Some(false) {
                        emit(&synthetic(
                            "poimen.disconnected",
                            json!({"reason": err.to_string()}),
                        ));
                    }
                    connected = Some(false);
                }
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }
}
