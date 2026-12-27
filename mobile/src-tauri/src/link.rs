//! The session with one paired machine: a Noise `IK` session over the relay (`start_session`),
//! requests as JSON lines, and the loop that keeps it: reconnect with backoff, never giving up,
//! and a heartbeat that ends a half-open connection.

use std::future::Future;
use std::time::Duration;

use poimen_link::{Session, StaticKey, random_bytes, start_session};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep, sleep_until, timeout};

use crate::backoff::{Backoff, Beat, Heartbeat};
use crate::machine_conn::{Call, CallError, Data, MachineConn};
use crate::machines::PairedMachine;
use crate::relay::{self, LinkError, STEP_TIMEOUT, Ws};

/// What `ping` tells about the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerInfo {
    pub version: String,
    pub protocol: u64,
}

/// An open session with a machine.
pub struct Link {
    ws: Ws,
    session: Session,
    /// Decrypted bytes after the last complete line.
    pending: Vec<u8>,
    next_id: u64,
    /// When the last frame came, a ping or pong of the relay included.
    last_heard: Instant,
}

/// A new session id for the relay: random, and never one of the pairing streams (`pair:`).
fn session_id() -> Result<String, LinkError> {
    let bytes = random_bytes::<8>().map_err(|e| LinkError::Handshake(e.to_string()))?;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("s-{hex}"))
}

/// Opens a session with `machine` as the device of `key`. A machine that does not know the key
/// (not paired, not confirmed yet, revoked) closes the stream without an answer.
pub async fn open(machine: &PairedMachine, key: &StaticKey) -> Result<Link, LinkError> {
    let mut ws = relay::connect(&machine.relay_url, &machine.machine_id, &session_id()?).await?;
    let handshake = |e: poimen_link::SessionError| LinkError::Handshake(e.to_string());
    let (start, first) = start_session(key, &machine.server_key).map_err(handshake)?;
    relay::send_binary(&mut ws, first).await?;
    let answer = timeout(STEP_TIMEOUT, relay::first_answer(&mut ws))
        .await
        .map_err(|_| LinkError::Timeout)??;
    let session = start.finish(&answer).map_err(handshake)?;
    Ok(Link {
        ws,
        session,
        pending: Vec::new(),
        next_id: 1,
        last_heard: Instant::now(),
    })
}

impl Link {
    /// Sends a request without waiting for its answer; its id.
    pub async fn send_request(&mut self, method: &str, params: Value) -> Result<String, LinkError> {
        let id = self.next_id.to_string();
        self.next_id += 1;
        let line = json!({ "id": id, "method": method, "params": params }).to_string() + "\n";
        let messages = self
            .session
            .seal(line.as_bytes())
            .map_err(|e| LinkError::Handshake(e.to_string()))?;
        for message in messages {
            relay::send_binary(&mut self.ws, message).await?;
        }
        Ok(id)
    }

    /// The next line of the machine, an answer or an event.
    pub async fn next_line(&mut self) -> Result<Value, LinkError> {
        loop {
            if let Some(end) = self.pending.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = self.pending.drain(..=end).collect();
                return serde_json::from_slice(&line)
                    .map_err(|e| LinkError::Protocol(e.to_string()));
            }
            let frame = relay::next_frame(&mut self.ws)
                .await
                .ok_or(LinkError::Closed)?;
            self.last_heard = Instant::now();
            let Some(payload) = frame else { continue };
            let plaintext = self
                .session
                .open(&payload)
                .map_err(|e| LinkError::Handshake(e.to_string()))?;
            self.pending.extend(plaintext);
        }
    }

    /// When the last frame of the machine or the relay arrived.
    pub fn last_heard(&self) -> Instant {
        self.last_heard
    }

    /// Sends a WebSocket ping: the relay's pong is a sign of life of the path, on a session that
    /// reads no request.
    pub async fn send_ping(&mut self) -> Result<(), LinkError> {
        relay::send_ping(&mut self.ws).await
    }

    /// Asks `ping` and waits for its answer.
    pub async fn ping(&mut self) -> Result<ServerInfo, LinkError> {
        let id = self.send_request("ping", json!({})).await?;
        let answer = timeout(STEP_TIMEOUT, async {
            loop {
                let line = self.next_line().await?;
                if line["id"] == json!(id) {
                    return Ok::<_, LinkError>(line);
                }
            }
        })
        .await
        .map_err(|_| LinkError::Timeout)??;
        let result = &answer["result"];
        match (result["version"].as_str(), result["protocol"].as_u64()) {
            (Some(version), Some(protocol)) => Ok(ServerInfo {
                version: version.to_string(),
                protocol,
            }),
            _ => Err(LinkError::Protocol(answer.to_string())),
        }
    }
}

/// How the connection of a machine is kept.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    pub first_retry: Duration,
    pub max_retry: Duration,
    pub heartbeat: Duration,
    pub heartbeat_timeout: Duration,
}

impl Default for Timing {
    /// A ping after 15 s of silence; the relay itself closes a device after 60 s.
    fn default() -> Self {
        Self {
            first_retry: Duration::from_secs(1),
            max_retry: Duration::from_secs(60),
            heartbeat: Duration::from_secs(15),
            heartbeat_timeout: Duration::from_secs(45),
        }
    }
}

/// The state of a machine's connection as the app shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Status {
    Connecting,
    #[serde(rename_all = "camelCase")]
    Connected {
        version: String,
    },
    /// The last attempt failed or the connection ended; the next one comes after `retry_in_ms`.
    #[serde(rename_all = "camelCase")]
    Waiting {
        error: String,
        retry_in_ms: u64,
    },
    /// The device key this machine was paired with is gone or cannot be read: no connection
    /// runs until the user pairs with the machine again.
    PairAgain,
    /// The machine closed [`REFUSALS`] attempts in a row without an answer: it no longer accepts
    /// the device's key, as far as the phone can tell. The attempts go on.
    NotAccepted,
}

/// How many unanswered attempts in a row make a machine [`Status::NotAccepted`].
const REFUSALS: u32 = 3;

/// What the loop of a machine reports.
#[derive(Debug, Clone, PartialEq)]
pub enum Report {
    Status(Status),
    /// The machine answered: it was reached now.
    Seen,
    /// A list or an event for the views.
    Data(Data),
}

/// Makes a connection to the machine.
pub trait Dial: Send {
    type Conn: Conn;
    fn dial(&mut self) -> impl Future<Output = Result<(Self::Conn, ServerInfo), LinkError>> + Send;
}

/// An open connection, as the loop uses it.
pub trait Conn: Send {
    /// Waits until the machine sends something, with what of it is for the views; an error when
    /// the connection ended.
    /// Runs in a `select!` against the heartbeat, so it must be cancel-safe: it only reads.
    fn heard(&mut self) -> impl Future<Output = Result<Option<Data>, LinkError>> + Send;
    /// Sends what reading made due (lists to ask again); runs outside the `select!`, so a send
    /// is never cut in half.
    fn flush(&mut self) -> impl Future<Output = Result<(), LinkError>> + Send;
    /// Sends the request of `call`; its answer goes to the call's reply, and a call still in
    /// flight when the connection ends is dropped, which tells its caller.
    fn call(&mut self, call: Call) -> impl Future<Output = Result<(), LinkError>> + Send;
    /// Asks the machine for a sign of life, without waiting for it.
    fn ping(&mut self) -> impl Future<Output = Result<(), LinkError>> + Send;
    /// When the quietest part of the connection last showed a sign of life.
    fn last_heard(&self) -> Instant;
}

/// Dials a paired machine through its relay with the device key.
pub struct RelayDial {
    pub machine: PairedMachine,
    pub key: StaticKey,
}

impl Dial for RelayDial {
    type Conn = MachineConn;

    async fn dial(&mut self) -> Result<(MachineConn, ServerInfo), LinkError> {
        MachineConn::open(&self.machine, &self.key).await
    }
}

/// Keeps the machine connected for as long as the task runs: dial, report, keep the connection
/// with the heartbeat, and after a failure or an end wait the backoff's delay and dial again.
/// The views' `calls` go to the open connection; while there is none they are refused at once,
/// never kept for the next one: a prompt or an answer is meant for the state the user saw.
pub async fn supervise<D: Dial>(
    mut dial: D,
    timing: Timing,
    mut calls: mpsc::UnboundedReceiver<Call>,
    mut report: impl FnMut(Report) + Send,
) {
    let mut backoff = Backoff::new(timing.first_retry, timing.max_retry);
    let mut unanswered = 0u32;
    loop {
        // A machine that does not accept the phone keeps saying so while it is asked again.
        if unanswered < REFUSALS {
            report(Report::Status(Status::Connecting));
        }
        let error = match refusing(dial.dial(), &mut calls).await {
            Ok((mut conn, info)) => {
                backoff.reset();
                unanswered = 0;
                // Seen first: `Connected` is the change the views read, and a connected machine
                // then shows when it was reached.
                report(Report::Seen);
                report(Report::Status(Status::Connected {
                    version: info.version,
                }));
                keep(&mut conn, &timing, &mut calls, &mut report).await
            }
            Err(error) => {
                unanswered = match error {
                    LinkError::Unanswered => unanswered.saturating_add(1),
                    _ => 0,
                };
                error
            }
        };
        let delay = backoff.next_delay();
        report(Report::Status(if unanswered < REFUSALS {
            Status::Waiting {
                error: error.to_string(),
                retry_in_ms: u64::try_from(delay.as_millis()).unwrap_or(u64::MAX),
            }
        } else {
            Status::NotAccepted
        }));
        refusing(sleep(delay), &mut calls).await;
    }
}

/// Runs `step` and refuses every call that arrives meanwhile: no connection is open.
async fn refusing<F: Future>(step: F, calls: &mut mpsc::UnboundedReceiver<Call>) -> F::Output {
    tokio::pin!(step);
    loop {
        tokio::select! {
            out = &mut step => return out,
            Some(call) = calls.recv() => {
                call.fail(CallError::new("not_connected", "the machine is not connected"));
            }
        }
    }
}

/// Runs an open connection until it ends or the heartbeat finds it half-open; why it ended.
async fn keep<C: Conn>(
    conn: &mut C,
    timing: &Timing,
    calls: &mut mpsc::UnboundedReceiver<Call>,
    report: &mut impl FnMut(Report),
) -> LinkError {
    let mut beat = Heartbeat::new(timing.heartbeat, timing.heartbeat_timeout, Instant::now());
    loop {
        tokio::select! {
            // `recv` is cancel-safe; the send runs in the branch, never cut by the heartbeat.
            Some(call) = calls.recv() => {
                if let Err(error) = conn.call(call).await {
                    return error;
                }
            }
            heard = conn.heard() => match heard {
                Ok(data) => {
                    beat.heard(conn.last_heard());
                    report(Report::Seen);
                    if let Some(data) = data {
                        report(Report::Data(data));
                    }
                    if let Err(error) = conn.flush().await {
                        return error;
                    }
                }
                Err(error) => return error,
            },
            () = sleep_until(beat.deadline()) => {
                // A pong or a relay ping counts, though no line came.
                beat.heard(conn.last_heard());
                match beat.tick(Instant::now()) {
                    Some(Beat::Ping) => {
                        if let Err(error) = conn.ping().await {
                            return error;
                        }
                    }
                    Some(Beat::Close) => return LinkError::Timeout,
                    None => {}
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "link_tests.rs"]
mod tests;
