//! One connection of the server: its role, its requests, and its attachment to a terminal.

use super::*;
use device_allow::Role;
use subscribers::Subscription;

/// What the server knows about a connection: set once when it is accepted, never changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConnectionContext {
    pub(crate) role: Role,
}

impl ConnectionContext {
    /// A connection on the local socket: every request the protocol has.
    pub(crate) const LOCAL: Self = Self { role: Role::Local };

    /// `Err(not_allowed)` for a request this connection may not make.
    fn admit(&self, shared: &Shared, request: &Request) -> Result<(), (ErrorCode, String)> {
        match &self.role {
            Role::Sandbox { key } => sandbox::admit(shared, key, request),
            _ => self.check(&request.method),
        }
    }

    /// `Err(not_allowed)` for a method a device may not call (ADR 0037).
    pub(crate) fn check(&self, method: &str) -> Result<(), (ErrorCode, String)> {
        match &self.role {
            Role::Local => Ok(()),
            Role::Device { .. } if device_allow::allows(method) => Ok(()),
            Role::Device { .. } => Err((
                ErrorCode::NotAllowed,
                format!("{method} is not allowed on a device connection"),
            )),
            // By its parameters too, see `admit`.
            Role::Sandbox { .. } => Ok(()),
        }
    }
}

/// Where a connection's responses go: straight to the socket, or, once it attached, through the
/// bounded queue of its writer thread (the stream records share that queue).
enum Out {
    Direct(Conn),
    Queue(SyncSender<Line>),
}

impl Out {
    fn send<T: serde::Serialize>(&mut self, value: &T) -> io::Result<()> {
        match self {
            Out::Direct(stream) => send(stream, value),
            Out::Queue(tx) => tx
                .send(Line {
                    text: line_of(value),
                    last: false,
                })
                .map_err(|_| io::ErrorKind::BrokenPipe.into()),
        }
    }
}

/// What a connection that attached to a terminal knows about it.
pub(crate) struct Attachment {
    pub(crate) stream: Arc<TermStream>,
    pub(crate) terminal_id: String,
    pub(crate) client_id: u64,
    pub(crate) mode: AttachMode,
}

pub(crate) fn handle_connection(shared: &Arc<Shared>, stream: Conn, conn: &ConnectionContext) {
    let mut attachment = None;
    serve_requests(shared, stream, conn, &mut attachment);
    if let Some(a) = attachment {
        a.stream.detach(a.client_id);
    }
}

/// The longest request on the local socket; the largest ones carry a pasted text or a chunk of a
/// file.
const MAX_LOCAL_LINE: u64 = 64 * 1024 * 1024;
/// The longest request of a device or a sandbox, whose largest one is a prompt.
const MAX_LIMITED_LINE: u64 = 1024 * 1024;

/// The next line without its end, `None` at the end of the stream, `FileTooLarge` for one of more
/// than `limit` bytes, of which no more than that is kept.
fn request_line(reader: &mut impl BufRead, limit: u64) -> io::Result<Option<String>> {
    let mut line = Vec::new();
    // One more for the line end.
    let read = io::Read::take(reader, limit + 1).read_until(b'\n', &mut line)?;
    if read == 0 {
        return Ok(None);
    }
    if line.last() == Some(&b'\n') {
        line.pop();
    } else if read as u64 > limit {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let line = String::from_utf8(line).map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
    Ok(Some(line))
}

fn serve_requests(
    shared: &Arc<Shared>,
    stream: Conn,
    conn: &ConnectionContext,
    attachment: &mut Option<Attachment>,
) {
    let mut out = Out::Direct(stream.clone());
    let mut reader = BufReader::new(stream.clone());
    let limit = match conn.role {
        Role::Local => MAX_LOCAL_LINE,
        Role::Device { .. } | Role::Sandbox { .. } => MAX_LIMITED_LINE,
    };
    loop {
        let line = match request_line(&mut reader, limit) {
            Ok(Some(line)) => line,
            Ok(None) => return,
            Err(e) => {
                // The rest of a line that is too long is not read: the connection ends.
                if e.kind() == io::ErrorKind::FileTooLarge {
                    let _ = out.send(&Response::err(
                        None,
                        ErrorCode::InvalidRequest,
                        format!("a request is at most {limit} bytes"),
                    ));
                }
                return;
            }
        };
        if line.trim().is_empty() {
            continue;
        }
        let request = match proto::parse_request(&line) {
            Ok(r) => r,
            Err(response) => {
                if out.send(&response).is_err() {
                    return;
                }
                continue;
            }
        };
        // A revoked device gets nothing more, also on a connection opened before the revoke.
        if devices::revoked(shared, &conn.role) {
            let _ = out.send(&Response::err(
                Some(&request.id),
                ErrorCode::NotAllowed,
                "this device is not paired",
            ));
            return;
        }
        // Before every other branch: a device or a sandbox never reaches a method outside its list.
        if let Err((code, message)) = conn.admit(shared, &request) {
            if let Role::Device { device_id } = &conn.role {
                shared.log(
                    "device",
                    &format!("{device_id}: refused {}", request.method),
                );
            }
            if out
                .send(&Response::err(Some(&request.id), code, message))
                .is_err()
            {
                return;
            }
            continue;
        }
        if request.method == "events.subscribe" && attachment.is_none() {
            // The subscription is registered before the response is sent, so an event caused by
            // the next request on another connection is never missed.
            let info: EventsSubscribe = match parsed(&request) {
                Ok(p) => p,
                Err((code, message)) => {
                    let response = Response::err(Some(&request.id), code, message);
                    if out.send(&response).is_err() {
                        return;
                    }
                    continue;
                }
            };
            let device = matches!(conn.role, Role::Device { .. });
            // A device or a sandbox is no app: it answers no confirmation and is not counted among
            // the clients; a device gets no run events either.
            let app = conn.role == Role::Local;
            let declared = info.client.is_some() && app;
            let kind = match info.client {
                Some(c) if app => c.kind,
                _ => ClientKind::Unknown,
            };
            let Subscription { id, replay, events } = shared.add_subscriber(
                kind,
                declared,
                info.run_events && !device,
                info.confirms && app,
                // Closed when the subscriber falls behind (#2528).
                Some(stream.clone()),
            );
            // The client sends nothing more; the end of its side of the connection removes
            // the subscription, which also ends the loop below.
            let reader = stream.clone();
            let watcher = Arc::clone(shared);
            thread::spawn(move || {
                let mut sink = [0u8; 256];
                let mut reader = reader;
                while matches!(std::io::Read::read(&mut reader, &mut sink), Ok(n) if n > 0) {}
                watcher.remove_subscriber(id);
            });
            // A revoke ends the subscription at once, also where the transport has no shutdown
            // (named pipes); a device revoked meanwhile is refused here.
            let _revoke = match &conn.role {
                Role::Device { device_id } => {
                    let remover = Arc::clone(shared);
                    let ends = Box::new(move || remover.remove_subscriber(id));
                    match shared.devices.open_session(device_id, ends) {
                        Ok(guard) => Some(guard),
                        Err((code, message)) => {
                            shared.remove_subscriber(id);
                            let _ = out.send(&Response::err(Some(&request.id), code, message));
                            return;
                        }
                    }
                }
                Role::Local | Role::Sandbox { .. } => None,
            };
            let ok = Response::ok(&request.id, json!({ "subscribed": true }));
            if out.send(&ok).is_err() {
                return;
            }
            // From here the connection only carries events.
            let mut writer = stream;
            for mut event in replay.into_iter().chain(events.iter()) {
                if let Role::Sandbox { key } = &conn.role {
                    if !shared.has_access(key) {
                        break;
                    }
                    if !sandbox::shows(&event) {
                        continue;
                    }
                }
                if device {
                    if devices::revoked(shared, &conn.role) || !device_allow::shows(&event) {
                        continue;
                    }
                    device_allow::redact(&mut event);
                }
                if send(&mut writer, &event).is_err() {
                    break;
                }
            }
            shared.remove_subscriber(id);
            if events.is_full() {
                // Named pipes have no shutdown: this line tells the client to subscribe again.
                let _ = send(
                    &mut writer,
                    &Response::err(None, ErrorCode::Internal, "the subscription fell behind"),
                );
            }
            if devices::revoked(shared, &conn.role) {
                // The last line: why the events end (a response without an id).
                let _ = send(
                    &mut writer,
                    &Response::err(None, ErrorCode::NotAllowed, "this device is not paired"),
                );
            }
            return;
        }
        if request.method == "terminal.attach" {
            // On success the response (with the snapshot) is already queued for the client.
            match attach(shared, &request, &stream, attachment) {
                Ok(tx) => out = Out::Queue(tx),
                Err((code, message)) => {
                    let response = Response::err(Some(&request.id), code, message);
                    if out.send(&response).is_err() {
                        return;
                    }
                }
            }
            continue;
        }
        if request.method == "terminal.detach" {
            let response = match detach(&request, attachment.as_ref()) {
                Ok(()) => Response::ok(&request.id, json!({ "detached": true })),
                Err((code, message)) => Response::err(Some(&request.id), code, message),
            };
            let detached = response.error.is_none();
            // After the answer every handle of the connection is dropped, which closes it; the
            // caller then detaches (named pipes have no shutdown to wake the client's reader).
            if out.send(&response).is_err() || detached {
                return;
            }
            continue;
        }
        let response = match dispatch(shared, &request, attachment.as_ref(), conn) {
            Ok(result) => Response::ok(&request.id, result),
            Err((code, message)) => Response::err(Some(&request.id), code, message),
        };
        if out.send(&response).is_err() {
            return;
        }
    }
}

/// `terminal.detach`: allowed on a connection attached to that terminal.
pub(crate) fn detach(
    request: &Request,
    attachment: Option<&Attachment>,
) -> Result<(), (ErrorCode, String)> {
    let p: TerminalDetach = parsed(request)?;
    match attachment {
        Some(a) if a.terminal_id == p.terminal_id => Ok(()),
        _ => Err((
            ErrorCode::InvalidRequest,
            format!("this connection is not attached to {}", p.terminal_id),
        )),
    }
}

/// `terminal.attach`: registers the connection with the terminal's stream and starts the writer
/// thread that owns the socket's write side from now on.
fn attach(
    shared: &Arc<Shared>,
    request: &Request,
    stream: &Conn,
    attachment: &mut Option<Attachment>,
) -> Result<SyncSender<Line>, (ErrorCode, String)> {
    let p: TerminalAttach = parsed(request)?;
    if attachment.is_some() {
        return Err((
            ErrorCode::InvalidRequest,
            "this connection is already attached".into(),
        ));
    }
    shared.revive_ended(&p.terminal_id, p.mode);
    let term = {
        let inner = lock(&shared.inner);
        let entry = inner
            .terminals
            .iter()
            .find(|t| t.info.id == p.terminal_id)
            .ok_or_else(|| not_found("terminal", &p.terminal_id))?;
        Arc::clone(&entry.stream)
    };
    let writer_stream = stream.clone();
    let (tx, rx) = sync_channel(CLIENT_QUEUE);
    let link = Arc::new(Link::new());
    let attached = term.attach(
        &request.id,
        p.mode,
        p.take_over,
        tx.clone(),
        Arc::clone(&link),
    )?;
    let terminal_id = p.terminal_id.clone();
    let resyncing = Arc::clone(&term);
    let client_id = attached.client_id;
    thread::spawn(move || {
        write_stream(
            writer_stream,
            &rx,
            &link,
            &terminal_id,
            &resyncing,
            client_id,
        );
    });
    // Only a controller wakes a hibernated agent (ADR 0014); an observer triggers nothing.
    if attached.mode == AttachMode::Control {
        shared.controller_attached(&term, &p.terminal_id);
    }
    *attachment = Some(Attachment {
        stream: term,
        terminal_id: p.terminal_id,
        client_id: attached.client_id,
        mode: attached.mode,
    });
    Ok(tx)
}

impl Server {
    /// Pairs a device named `name` and serves the connections of a second socket at `socket` as
    /// its own (`device_allow.rs`), beside the local socket; returns its id. Only tests open a
    /// device connection on a socket.
    #[cfg(test)]
    pub(crate) fn serve_devices_at(&self, socket: &Path, name: &str) -> io::Result<String> {
        let listener = Listener::bind(socket)?;
        let link = self.devices();
        let key = poimen_link::StaticKey::generate().map_err(io::Error::other)?;
        let device_id = link.pair(name, key.public())?.id;
        let id = device_id.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = link.serve(&id, stream);
            }
        });
        Ok(device_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_read_up_to_the_limit_and_no_further() {
        let mut input = &b"12345\n\n123456\nrest"[..];
        assert_eq!(request_line(&mut input, 5).unwrap().unwrap(), "12345");
        assert_eq!(request_line(&mut input, 5).unwrap().unwrap(), "");
        let e = request_line(&mut input, 5).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::FileTooLarge);

        let mut last = &b"12345"[..];
        assert_eq!(request_line(&mut last, 5).unwrap().unwrap(), "12345");
        assert_eq!(request_line(&mut last, 5).unwrap(), None);
    }
}
