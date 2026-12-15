//! One WebSocket connection, a machine's or a device's, with its heartbeat.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use ed25519_dalek::{Signature, VerifyingKey};
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, Interval, MissedTickBehavior};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{Bytes, Message};

use crate::Relay;
use crate::machine::{DEVICE_QUEUE, MACHINE_QUEUE, ToMachine};
use crate::wire::{
    DEVICE_PATH, DeviceToRelay, MACHINE_PATH, MAX_SESSION_LEN, MachineToRelay, RelayToDevice,
    RelayToMachine, STREAM_ID_LEN, StreamId, machine_id, signed_challenge, split_stream_frame,
    stream_frame,
};

/// The largest control message (a registration is about 300 bytes).
const CONTROL_LIMIT: usize = 4096;

#[derive(Clone, Copy)]
enum Role {
    Machine,
    Device,
}

pub(crate) async fn run<S>(relay: Arc<Relay>, stream: S)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut role = None;
    // The signature is the one of tungstenite's handshake callback.
    #[allow(clippy::result_large_err)]
    let callback = |request: &Request, response: Response| -> Result<Response, ErrorResponse> {
        role = match request.uri().path() {
            MACHINE_PATH => Some(Role::Machine),
            DEVICE_PATH => Some(Role::Device),
            _ => None,
        };
        if role.is_some() {
            Ok(response)
        } else {
            let mut refusal = ErrorResponse::new(None);
            *refusal.status_mut() = StatusCode::NOT_FOUND;
            Err(refusal)
        }
    };
    // Room for the control messages also when the payload limit is small.
    let limit = (relay.config.max_frame_bytes + STREAM_ID_LEN).max(CONTROL_LIMIT);
    let ws_config = WebSocketConfig::default()
        .max_message_size(Some(limit))
        .max_frame_size(Some(limit));
    let handshake =
        tokio_tungstenite::accept_hdr_async_with_config(stream, callback, Some(ws_config));
    let ws = match tokio::time::timeout(relay.config.idle_timeout, handshake).await {
        Ok(Ok(ws)) => ws,
        Ok(Err(e)) => return relay.log.line(&format!("WebSocket handshake refused: {e}")),
        Err(_) => return relay.log.line("WebSocket handshake timed out"),
    };
    let mut socket = Socket::new(ws, &relay);
    match role {
        Some(Role::Machine) => machine(&relay, &mut socket).await,
        Some(Role::Device) => device(&relay, &mut socket).await,
        None => {}
    }
}

/// A WebSocket and the time anything last arrived on it.
struct Socket<S> {
    ws: WebSocketStream<S>,
    last_seen: Instant,
    idle_timeout: Duration,
}

/// What arrived on a socket, with pings and pongs already handled.
enum Incoming {
    Text(String),
    Binary(Bytes),
    Ended,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Socket<S> {
    fn new(ws: WebSocketStream<S>, relay: &Relay) -> Self {
        Self {
            ws,
            last_seen: Instant::now(),
            idle_timeout: relay.config.idle_timeout,
        }
    }

    /// The next message; `None` for a ping or pong, which only count as a sign of life.
    async fn receive(&mut self) -> Option<Incoming> {
        let message = match self.ws.next().await {
            Some(Ok(message)) => message,
            Some(Err(_)) | None => return Some(Incoming::Ended),
        };
        self.last_seen = Instant::now();
        match message {
            Message::Text(text) => Some(Incoming::Text(text.to_string())),
            Message::Binary(bytes) => Some(Incoming::Binary(bytes)),
            Message::Close(_) => Some(Incoming::Ended),
            Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => None,
        }
    }

    /// Pings the peer at a heartbeat; `false` when it has been silent past the idle timeout.
    async fn beat(&mut self) -> bool {
        if self.last_seen.elapsed() >= self.idle_timeout {
            return false;
        }
        self.send(Message::Ping(Bytes::new())).await
    }

    /// Sends a message; `false` when the peer cannot take it within the idle timeout.
    async fn send(&mut self, message: Message) -> bool {
        matches!(
            tokio::time::timeout(self.idle_timeout, self.ws.send(message)).await,
            Ok(Ok(()))
        )
    }

    async fn send_json(&mut self, value: &impl Serialize) -> bool {
        match serde_json::to_string(value) {
            Ok(text) => self.send(Message::Text(text.into())).await,
            Err(_) => false,
        }
    }

    /// The first message, which has to be a text frame and arrive within the idle timeout.
    async fn first_text(&mut self) -> Option<String> {
        let deadline = self.last_seen + self.idle_timeout;
        loop {
            match tokio::time::timeout_at(deadline, self.receive()).await {
                Ok(Some(Incoming::Text(text))) => return Some(text),
                Ok(None) => continue,
                Ok(Some(_)) | Err(_) => return None,
            }
        }
    }

    async fn close(&mut self) {
        let _ = tokio::time::timeout(self.idle_timeout, self.ws.close(None)).await;
    }
}

/// Short enough for a log line, long enough to tell machines apart.
fn short(id: &str) -> &str {
    id.get(..12).unwrap_or(id)
}

/// Checks the access token and the proof of the key; the machine id on success.
fn verify_register(relay: &Relay, nonce: &[u8], text: &str) -> Result<String, &'static str> {
    let Ok(MachineToRelay::Register {
        token,
        public_key,
        signature,
    }) = serde_json::from_str(text)
    else {
        return Err("expected a registration");
    };
    if !relay.token_matches(&token) {
        return Err("access token refused");
    }
    let key: [u8; 32] = hex::decode(&public_key)
        .ok()
        .and_then(|k| k.try_into().ok())
        .ok_or("invalid public key")?;
    let signature: [u8; 64] = hex::decode(&signature)
        .ok()
        .and_then(|s| s.try_into().ok())
        .ok_or("invalid signature")?;
    VerifyingKey::from_bytes(&key)
        .and_then(|k| k.verify_strict(&signed_challenge(nonce), &Signature::from_bytes(&signature)))
        .map_err(|_| "proof of the key failed")?;
    Ok(machine_id(&key))
}

/// The ticks at which a connection is pinged and checked for silence.
fn heartbeat(relay: &Relay) -> Interval {
    let period = relay.config.heartbeat_interval;
    let mut heartbeat = tokio::time::interval_at(Instant::now() + period, period);
    heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);
    heartbeat
}

async fn machine<S: AsyncRead + AsyncWrite + Unpin>(relay: &Relay, socket: &mut Socket<S>) {
    let mut nonce = [0u8; 32];
    if getrandom::fill(&mut nonce).is_err() {
        return relay.log.line("no randomness for a challenge");
    }
    let challenge = RelayToMachine::Challenge {
        nonce: hex::encode(nonce),
    };
    if !socket.send_json(&challenge).await {
        return;
    }
    let Some(text) = socket.first_text().await else {
        return relay.log.line("machine refused: no registration");
    };
    let id = match verify_register(relay, &nonce, &text) {
        Ok(id) => id,
        Err(reason) => {
            relay.log.line(&format!("machine refused: {reason}"));
            let error = RelayToMachine::Error {
                reason: reason.into(),
            };
            if socket.send_json(&error).await {
                socket.close().await;
            }
            return;
        }
    };
    let (tx, mut rx) = mpsc::channel(MACHINE_QUEUE);
    let registration = relay.machines.register(&id, tx);
    let verb = if registration.took_over {
        "re-registered"
    } else {
        "registered"
    };
    relay.log.line(&format!("machine {} {verb}", short(&id)));
    let mut devices: HashMap<StreamId, mpsc::Sender<Bytes>> = HashMap::new();
    let mut next_stream: StreamId = 0;
    let mut heartbeat = heartbeat(relay);
    let mut alive = socket
        .send_json(&RelayToMachine::Registered {
            machine: id.clone(),
        })
        .await;
    while alive {
        tokio::select! {
            incoming = socket.receive() => match incoming {
                None => {}
                Some(Incoming::Ended) => alive = false,
                Some(Incoming::Binary(frame)) => {
                    let Some((stream, payload)) = split_stream_frame(&frame) else { continue };
                    if payload.len() > relay.config.max_frame_bytes {
                        relay.log.line(&format!("machine {} closed: frame over the size limit", short(&id)));
                        break;
                    }
                    let Some(device) = devices.get(&stream) else { continue };
                    if device.try_send(frame.slice(frame.len() - payload.len()..)).is_err() {
                        devices.remove(&stream);
                        alive = socket.send_json(&RelayToMachine::Close { stream }).await;
                    }
                }
                Some(Incoming::Text(text)) => match serde_json::from_str(&text) {
                    Ok(MachineToRelay::Close { stream }) => {
                        devices.remove(&stream);
                    }
                    _ => alive = false,
                },
            },
            Some(message) = rx.recv() => match message {
                ToMachine::Open { session, device, reply } => {
                    while devices.contains_key(&next_stream) {
                        next_stream = next_stream.wrapping_add(1);
                    }
                    let stream = next_stream;
                    next_stream = next_stream.wrapping_add(1);
                    devices.insert(stream, device);
                    alive = socket.send_json(&RelayToMachine::Open { stream, session }).await;
                    let _ = reply.send(stream);
                }
                ToMachine::Frame { stream, payload } => {
                    if devices.contains_key(&stream) {
                        alive = socket.send(Message::Binary(stream_frame(stream, &payload).into())).await;
                    }
                }
                ToMachine::Closed { stream } => {
                    if devices.remove(&stream).is_some() {
                        alive = socket.send_json(&RelayToMachine::Close { stream }).await;
                    }
                }
            },
            () = registration.replaced.notified() => {
                relay.log.line(&format!("machine {} replaced by a new registration", short(&id)));
                let error = RelayToMachine::Error { reason: "replaced by a new registration".into() };
                if socket.send_json(&error).await {
                    socket.close().await;
                }
                break;
            }
            _ = heartbeat.tick() => {
                if !socket.beat().await {
                    relay.log.line(&format!("machine {} closed: no heartbeat", short(&id)));
                    alive = false;
                }
            }
        }
    }
    relay.machines.unregister(&id, registration.generation);
    relay
        .log
        .line(&format!("machine {} disconnected", short(&id)));
}

async fn device<S: AsyncRead + AsyncWrite + Unpin>(relay: &Relay, socket: &mut Socket<S>) {
    let Some(text) = socket.first_text().await else {
        return relay.log.line("device refused: no connect");
    };
    let Ok(DeviceToRelay::Connect { machine, session }) = serde_json::from_str(&text) else {
        return refuse_device(relay, socket, "expected a connect").await;
    };
    if session.len() > MAX_SESSION_LEN {
        return refuse_device(relay, socket, "session id too long").await;
    }
    let Some(machine_tx) = relay.machines.lookup(&machine) else {
        return refuse_device(relay, socket, "unknown machine").await;
    };
    let (device_tx, mut device_rx) = mpsc::channel(DEVICE_QUEUE);
    let (reply_tx, reply_rx) = oneshot::channel();
    let open = ToMachine::Open {
        session,
        device: device_tx,
        reply: reply_tx,
    };
    let stream = match machine_tx.send(open).await {
        Ok(()) => reply_rx.await.ok(),
        Err(_) => None,
    };
    let Some(stream) = stream else {
        return refuse_device(relay, socket, "unknown machine").await;
    };
    let mut heartbeat = heartbeat(relay);
    let mut alive = socket.send_json(&RelayToDevice::Connected).await;
    while alive {
        tokio::select! {
            incoming = socket.receive() => match incoming {
                None => {}
                Some(Incoming::Binary(payload)) if payload.len() <= relay.config.max_frame_bytes => {
                    alive = machine_tx.send(ToMachine::Frame { stream, payload }).await.is_ok();
                }
                Some(Incoming::Binary(_)) => {
                    relay.log.line("device closed: frame over the size limit");
                    alive = false;
                }
                Some(Incoming::Text(_)) | Some(Incoming::Ended) => alive = false,
            },
            payload = device_rx.recv() => match payload {
                Some(payload) => alive = socket.send(Message::Binary(payload)).await,
                None => {
                    socket.close().await;
                    alive = false;
                }
            },
            _ = heartbeat.tick() => {
                if !socket.beat().await {
                    relay.log.line(&format!("device of machine {} closed: no heartbeat", short(&machine)));
                    alive = false;
                }
            }
        }
    }
    tokio::spawn(async move {
        let _ = machine_tx.send(ToMachine::Closed { stream }).await;
    });
}

async fn refuse_device<S: AsyncRead + AsyncWrite + Unpin>(
    relay: &Relay,
    socket: &mut Socket<S>,
    reason: &str,
) {
    relay.log.line(&format!("device refused: {reason}"));
    let error = RelayToDevice::Error {
        reason: reason.into(),
    };
    if socket.send_json(&error).await {
        socket.close().await;
    }
}
