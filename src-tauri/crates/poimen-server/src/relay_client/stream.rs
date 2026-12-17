//! The device streams of one relay connection: the Noise `IK` session of each, the check of the
//! device key against `devices.json`, and the bridge of the plaintext to `serve_requests`.
//!
//! A stream starts in the handshake: its first payload is the device's first message. Only when
//! the device proved a key that is paired does the server answer and open a connection with the
//! `Device` role ([`DeviceLink::serve_with`]); any other first payload closes the stream.
//!
//! The bridge is a local socket pair, as `stdio.rs` bridges bytes: the server's end goes to
//! `serve_requests`, two threads copy the relay client's end, one writing the decrypted requests
//! into it, one reading the answers and events, which the connection seals and sends.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};
use std::thread;

use poimen_client::transport::{Conn, Listener};
use poimen_link::{MAX_PLAINTEXT, Session, StaticKey, receive_session};
use poimen_relay::wire::StreamId;
use tokio::sync::mpsc;

use crate::DeviceLink;

/// Requests of one device waiting for `serve_requests`; more closes the stream as too fast.
const TO_SERVER_QUEUE: usize = 64;
/// The most device streams one relay connection holds at a time.
const MAX_STREAMS: usize = 64;

/// Serial numbers of streams, so a message of a closed stream never reaches a later one that the
/// relay gave the same id.
static NEXT_SERIAL: AtomicU64 = AtomicU64::new(1);

/// What the bridge threads and a revoke tell the connection.
pub(super) enum Up {
    /// Plaintext the server wrote for the device.
    Data {
        stream: StreamId,
        serial: u64,
        bytes: Vec<u8>,
    },
    /// The server's side ended: the connection was closed, or the device revoked.
    Ended { stream: StreamId, serial: u64 },
}

/// What the connection sends to the relay.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Out {
    /// A payload (a handshake answer or a ciphertext) for the stream.
    Frame(StreamId, Vec<u8>),
    /// The stream is over.
    Close(StreamId),
}

enum State {
    /// Waiting for the device's first message.
    Handshake,
    Open {
        session: Session,
        to_server: SyncSender<Vec<u8>>,
        conn: Conn,
    },
}

struct Entry {
    serial: u64,
    state: State,
}

impl Drop for Entry {
    fn drop(&mut self) {
        if let State::Open { conn, .. } = &self.state {
            // Ends the reading thread and, through the socket pair, `serve_requests`.
            let _ = conn.shutdown();
        }
    }
}

/// The streams of one relay connection; dropping it ends them all.
pub(super) struct Streams {
    link: DeviceLink,
    server_key: StaticKey,
    /// The answers and events, from the reading threads.
    data: mpsc::Sender<Up>,
    /// The end of a session by a revoke, which must not wait.
    ended: mpsc::UnboundedSender<Up>,
    /// Where the socket pairs are made: the server's private socket directory.
    dir: PathBuf,
    entries: HashMap<StreamId, Entry>,
}

impl Streams {
    pub(super) fn new(
        link: DeviceLink,
        server_key: StaticKey,
        data: mpsc::Sender<Up>,
        ended: mpsc::UnboundedSender<Up>,
        dir: PathBuf,
    ) -> Self {
        Self {
            link,
            server_key,
            data,
            ended,
            dir,
            entries: HashMap::new(),
        }
    }

    fn log(&self, message: &str) {
        self.link.shared.log("relay", message);
    }

    /// The relay opened a stream for a device.
    pub(super) fn open(&mut self, stream: StreamId) -> Vec<Out> {
        self.entries.remove(&stream);
        if self.entries.len() >= MAX_STREAMS {
            self.log("refused a device stream: too many open");
            return vec![Out::Close(stream)];
        }
        let serial = NEXT_SERIAL.fetch_add(1, Ordering::Relaxed);
        self.entries.insert(
            stream,
            Entry {
                serial,
                state: State::Handshake,
            },
        );
        Vec::new()
    }

    /// The relay closed the stream (the device went away).
    pub(super) fn closed_by_relay(&mut self, stream: StreamId) {
        self.entries.remove(&stream);
    }

    /// A payload of the device.
    pub(super) fn receive(&mut self, stream: StreamId, payload: &[u8]) -> Vec<Out> {
        let Some(entry) = self.entries.get_mut(&stream) else {
            return Vec::new();
        };
        match &mut entry.state {
            State::Handshake => {
                let serial = entry.serial;
                match self.accept(stream, serial, payload) {
                    Ok(answer) => vec![Out::Frame(stream, answer)],
                    Err(reason) => {
                        self.log(&format!("closed a device stream: {reason}"));
                        self.close(stream)
                    }
                }
            }
            State::Open {
                session, to_server, ..
            } => {
                let Ok(plaintext) = session.open(payload) else {
                    self.log("closed a device stream: a message did not decrypt");
                    return self.close(stream);
                };
                match to_server.try_send(plaintext) {
                    Ok(()) => Vec::new(),
                    Err(TrySendError::Full(_)) => {
                        self.log("closed a device stream: requests faster than served");
                        self.close(stream)
                    }
                    Err(TrySendError::Disconnected(_)) => self.close(stream),
                }
            }
        }
    }

    /// What a bridge thread or a revoke reported.
    pub(super) fn up(&mut self, up: Up) -> Vec<Out> {
        let (stream, serial) = match &up {
            Up::Data { stream, serial, .. } | Up::Ended { stream, serial } => (*stream, *serial),
        };
        let Some(entry) = self.entries.get_mut(&stream).filter(|e| e.serial == serial) else {
            return Vec::new();
        };
        let (Up::Data { bytes, .. }, State::Open { session, .. }) = (up, &mut entry.state) else {
            return self.close(stream);
        };
        match session.seal(&bytes) {
            Ok(messages) => messages
                .into_iter()
                .map(|m| Out::Frame(stream, m))
                .collect(),
            Err(_) => self.close(stream),
        }
    }

    fn close(&mut self, stream: StreamId) -> Vec<Out> {
        self.entries.remove(&stream);
        vec![Out::Close(stream)]
    }

    /// Runs the server's side of the handshake and, for a paired key, opens the bridge; the
    /// answer for the device.
    fn accept(&mut self, stream: StreamId, serial: u64, first: &[u8]) -> Result<Vec<u8>, String> {
        let offer = receive_session(&self.server_key, first).map_err(|e| e.to_string())?;
        let devices = &self.link.shared.devices;
        let device_id = devices
            .device_of_key(&offer.device_key())
            .ok_or("its key is not paired")?;
        let (session, answer) = offer.accept().map_err(|e| e.to_string())?;
        let (server_end, relay_end) =
            socket_pair(&self.dir, serial).map_err(|e| format!("no socket pair: {e}"))?;
        let closer = server_end.clone();
        let ended = self.ended.clone();
        let close = Box::new(move || {
            let _ = closer.shutdown();
            let _ = ended.send(Up::Ended { stream, serial });
        });
        // Checks the device again under the list's lock, so a revoke since the lookup wins.
        self.link
            .serve_with(&device_id, server_end, close)
            .map_err(|(_, message)| message)?;
        let (to_server, requests) = sync_channel(TO_SERVER_QUEUE);
        spawn_writer(relay_end.clone(), requests);
        spawn_reader(relay_end.clone(), self.data.clone(), stream, serial);
        if let Some(entry) = self.entries.get_mut(&stream) {
            entry.state = State::Open {
                session,
                to_server,
                conn: relay_end,
            };
        }
        self.log(&format!("device {device_id} connected through the relay"));
        Ok(answer)
    }
}

/// A connected pair of local sockets: (the server's end, the relay client's end). Made in the
/// server's private socket directory and unlinked at once.
fn socket_pair(dir: &Path, serial: u64) -> std::io::Result<(Conn, Conn)> {
    let path = dir.join(format!("relay-{}-{serial}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = Listener::bind(&path)?;
    let pair = Conn::connect(&path).and_then(|relay_end| Ok((listener.accept()?, relay_end)));
    drop(listener);
    let _ = std::fs::remove_file(&path);
    pair
}

/// Writes the device's decrypted requests into the bridge, in order.
fn spawn_writer(conn: Conn, requests: std::sync::mpsc::Receiver<Vec<u8>>) {
    thread::spawn(move || {
        for bytes in requests {
            if (&conn).write_all(&bytes).is_err() {
                break;
            }
        }
        // The device is gone: `serve_requests` reads the end of the stream.
        let _ = conn.shutdown_write();
    });
}

/// Reads what the server writes for the device until the bridge ends; the end goes after the
/// last data on the same queue, so nothing written before it is lost.
fn spawn_reader(conn: Conn, data: mpsc::Sender<Up>, stream: StreamId, serial: u64) {
    thread::spawn(move || {
        let mut buf = vec![0u8; MAX_PLAINTEXT];
        loop {
            let n = match (&conn).read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            let up = Up::Data {
                stream,
                serial,
                bytes: buf[..n].to_vec(),
            };
            if data.blocking_send(up).is_err() {
                return;
            }
        }
        let _ = data.blocking_send(Up::Ended { stream, serial });
    });
}
