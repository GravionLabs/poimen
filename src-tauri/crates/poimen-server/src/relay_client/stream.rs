//! The device streams of one relay connection: the Noise `IK` session of each, the check of the
//! device key against `devices.json`, and the bridge of the plaintext to `serve_requests`; or,
//! for a stream whose session id is `pair:<offer id>`, the pairing handshake of that offer.
//!
//! A session stream starts in the handshake: its first payload is the device's first message.
//! Only when the device proved a key that is paired does the server answer and open a connection
//! with the `Device` role ([`DeviceLink::serve_with`]); any other first payload closes the stream.
//!
//! A pairing stream is opened only for an open offer. Its payloads are the bytes of the pairing
//! messages (each with its two-byte length), which [`DeviceLink::accept_pairing_of`] reads on a
//! thread of its own through an in-process pair; it never reaches `serve_requests`, and the
//! stream closes when the handshake ended, whatever its outcome.
//!
//! The bridge is an in-process pair ([`Conn::pair`]), as `stdio.rs` bridges bytes: the server's
//! end goes to `serve_requests`, two threads copy the relay client's end, one writing the
//! decrypted requests into it, one reading the answers and events, which the connection seals and
//! sends. No named pipe: its shutdown does nothing on Windows, and the reading thread's handle
//! would keep a closed stream's connection alive.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};
use std::thread;
use std::time::Duration;

use poimen_client::transport::Conn;
use poimen_link::{MAX_PLAINTEXT, Session, StaticKey, is_offer_id, receive_session};
use poimen_relay::wire::StreamId;
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::{DeviceLink, now_millis};

/// The session id prefix of a pairing stream; the offer id follows.
const PAIRING_SESSION: &str = "pair:";
/// How long the pairing handshake waits for each message of the device.
const PAIRING_READ_TIMEOUT: Duration = Duration::from_secs(30);
/// Requests of one device waiting for `serve_requests`; more closes the stream as too fast.
const TO_SERVER_QUEUE: usize = 64;
/// The most sessions of paired devices one relay connection holds at a time.
const MAX_SESSIONS: usize = 64;
/// The most streams waiting for the device's first message. Whoever knows the machine id can open
/// them, so they take no room from the sessions, and a further one ends the oldest: a phone sends
/// its message at once, a stream that only holds the place does not.
const MAX_HANDSHAKES: usize = 16;
/// How long a stream waits for the device's first message.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// The most pairing handshakes at a time; only an open offer's id starts one.
const MAX_PAIRINGS: usize = 8;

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
    /// Waiting for the device's first message, until `until`.
    Handshake { until: Instant },
    Open {
        session: Session,
        to_server: SyncSender<Vec<u8>>,
        conn: Conn,
    },
    /// The pairing handshake runs on a thread; payloads go to it as they come.
    Pairing {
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
        if let State::Open { conn, .. } | State::Pairing { conn, .. } = &self.state {
            // Ends the reading thread and, through the pair, `serve_requests` or the pairing.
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
    entries: HashMap<StreamId, Entry>,
}

impl Streams {
    pub(super) fn new(
        link: DeviceLink,
        server_key: StaticKey,
        data: mpsc::Sender<Up>,
        ended: mpsc::UnboundedSender<Up>,
    ) -> Self {
        Self {
            link,
            server_key,
            data,
            ended,
            entries: HashMap::new(),
        }
    }

    fn log(&self, message: &str) {
        self.link.shared.log("relay", message);
    }

    /// The relay opened a stream for a device; `session` is the id the device chose.
    pub(super) fn open(&mut self, stream: StreamId, session: &str) -> Vec<Out> {
        self.entries.remove(&stream);
        let mut outs = Vec::new();
        let serial = NEXT_SERIAL.fetch_add(1, Ordering::Relaxed);
        let state = match session.strip_prefix(PAIRING_SESSION) {
            None => {
                outs = self.make_room();
                State::Handshake {
                    until: Instant::now() + HANDSHAKE_TIMEOUT,
                }
            }
            Some(offer_id) => match self.start_pairing(stream, serial, offer_id) {
                Ok(state) => state,
                Err(reason) => {
                    self.log(&format!("closed a pairing stream: {reason}"));
                    return vec![Out::Close(stream)];
                }
            },
        };
        self.entries.insert(stream, Entry { serial, state });
        outs
    }

    fn count(&self, state: impl Fn(&State) -> bool) -> usize {
        self.entries.values().filter(|e| state(&e.state)).count()
    }

    /// The waiting stream that ends first, and when.
    fn oldest_handshake(&self) -> Option<(StreamId, Instant)> {
        let waiting = self.entries.iter().filter_map(|(id, e)| match e.state {
            State::Handshake { until } => Some((e.serial, *id, until)),
            _ => None,
        });
        waiting.min().map(|(_, id, until)| (id, until))
    }

    /// Ends the oldest waiting stream when there are too many for another.
    fn make_room(&mut self) -> Vec<Out> {
        if self.count(|s| matches!(s, State::Handshake { .. })) < MAX_HANDSHAKES {
            return Vec::new();
        }
        let Some((oldest, _)) = self.oldest_handshake() else {
            return Vec::new();
        };
        self.log("closed a device stream: too many wait for a first message");
        self.close(oldest)
    }

    /// When [`Streams::expire`] has something to do.
    pub(super) fn deadline(&self) -> Option<Instant> {
        self.oldest_handshake().map(|(_, until)| until)
    }

    /// Closes the streams whose device sent nothing in time.
    pub(super) fn expire(&mut self) -> Vec<Out> {
        let mut outs = Vec::new();
        while let Some((stream, until)) = self.oldest_handshake()
            && until <= Instant::now()
        {
            self.log("closed a device stream: no first message in time");
            outs.extend(self.close(stream));
        }
        outs
    }

    /// Starts the pairing handshake of an open offer on a thread; the payloads of the stream go
    /// to it, its messages back as they are, and its end closes the stream.
    fn start_pairing(
        &self,
        stream: StreamId,
        serial: u64,
        offer_id: &str,
    ) -> Result<State, &'static str> {
        if !is_offer_id(offer_id) {
            return Err("the offer id is malformed");
        }
        if !self
            .link
            .shared
            .devices
            .offer_is_open(offer_id, now_millis())
        {
            return Err("no open offer has that id");
        }
        if self.count(|s| matches!(s, State::Pairing { .. })) >= MAX_PAIRINGS {
            return Err("too many at a time");
        }
        let (server_end, relay_end) = Conn::pair();
        let _ = server_end.set_read_timeout(Some(PAIRING_READ_TIMEOUT));
        let (to_server, payloads) = sync_channel(TO_SERVER_QUEUE);
        spawn_writer(relay_end.clone(), payloads);
        spawn_reader(relay_end.clone(), self.data.clone(), stream, serial);
        let link = self.link.clone();
        let offer_id = offer_id.to_string();
        thread::spawn(move || {
            // The outcome is logged and published by `accept_pairing_of`.
            let _ = link.accept_pairing_of(Some(&offer_id), &mut &server_end);
            // The reader sends what is left, then the end, which closes the stream.
            let _ = server_end.shutdown();
        });
        Ok(State::Pairing {
            to_server,
            conn: relay_end,
        })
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
            State::Handshake { .. } => {
                let serial = entry.serial;
                match self.accept(stream, serial, payload) {
                    Ok(answer) => vec![Out::Frame(stream, answer)],
                    Err(reason) => {
                        self.log(&format!("closed a device stream: {reason}"));
                        self.close(stream)
                    }
                }
            }
            State::Open { session, .. } => {
                let Ok(plaintext) = session.open(payload) else {
                    self.log("closed a device stream: a message did not decrypt");
                    return self.close(stream);
                };
                self.forward(stream, plaintext)
            }
            State::Pairing { .. } => self.forward(stream, payload.to_vec()),
        }
    }

    /// Hands bytes of the device to the bridge of an open or pairing stream.
    fn forward(&mut self, stream: StreamId, bytes: Vec<u8>) -> Vec<Out> {
        let to_server = match self.entries.get(&stream).map(|e| &e.state) {
            Some(State::Open { to_server, .. } | State::Pairing { to_server, .. }) => to_server,
            _ => return Vec::new(),
        };
        match to_server.try_send(bytes) {
            Ok(()) => Vec::new(),
            Err(TrySendError::Full(_)) => {
                self.log("closed a device stream: requests faster than served");
                self.close(stream)
            }
            Err(TrySendError::Disconnected(_)) => self.close(stream),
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
        let Up::Data { bytes, .. } = up else {
            return self.close(stream);
        };
        let session = match &mut entry.state {
            State::Open { session, .. } => session,
            // A pairing message goes out as the handshake wrote it.
            State::Pairing { .. } => return vec![Out::Frame(stream, bytes)],
            State::Handshake { .. } => return self.close(stream),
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
        if self.count(|s| matches!(s, State::Open { .. })) >= MAX_SESSIONS {
            return Err("too many sessions".into());
        }
        let (session, answer) = offer.accept().map_err(|e| e.to_string())?;
        let (server_end, relay_end) = Conn::pair();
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

#[cfg(test)]
#[path = "stream_tests.rs"]
mod tests;
