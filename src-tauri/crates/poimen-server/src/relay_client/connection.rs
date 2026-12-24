//! One connection to the relay: connect (TLS for `wss://`), register with the access token and
//! the proof of the machine key, then carry the device streams until the connection ends, the
//! relay falls silent or the supervisor stops it.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use ed25519_dalek::{Signer, SigningKey};
use futures_util::{SinkExt, StreamExt};
use poimen_relay::wire::{
    MACHINE_PATH, MachineToRelay, RelayToMachine, STREAM_ID_LEN, signed_challenge,
    split_stream_frame, stream_frame,
};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, MissedTickBehavior, sleep_until, timeout};
use tokio_rustls::{TlsConnector, rustls};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::http::Uri;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::{WebSocketStream, client_async_with_config};

use super::stream::{Out, Streams};
use super::{Attempt, STABLE, Target, machine_key};
use crate::DeviceLink;

/// How long connecting, TLS, the WebSocket handshake and each step of the registration may take.
const STEP_TIMEOUT: Duration = Duration::from_secs(20);
/// How often the client pings the relay.
const HEARTBEAT: Duration = Duration::from_secs(20);
/// A relay from which nothing arrived for this long is gone (a half-open socket): reconnect.
const IDLE_TIMEOUT: Duration = Duration::from_secs(60);
/// The largest frame: the relay's default payload limit and the stream id.
const MAX_FRAME: usize = 1024 * 1024 + STREAM_ID_LEN;
/// Answers and events of the devices waiting to be sealed and sent.
const DATA_QUEUE: usize = 256;

trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

type Ws = WebSocketStream<Box<dyn Io>>;

/// One attempt: connects, registers and serves until the connection ends or `stop` turns true.
pub(super) async fn run(
    target: &Target,
    link: &DeviceLink,
    mut stop: watch::Receiver<bool>,
) -> Attempt {
    let shared = &link.shared;
    let server_key = match shared.devices.server_key() {
        Ok(key) => key,
        Err(e) => {
            shared.log("relay", &format!("server key unavailable: {e}"));
            return Attempt::Failed;
        }
    };
    let signing = machine_key(&server_key);
    let registered = tokio::select! {
        r = connect_and_register(target, &signing) => r,
        _ = stop.changed() => return Attempt::Failed,
    };
    let (mut ws, machine) = match registered {
        Ok(registered) => registered,
        Err(e) => {
            shared.log("relay", &format!("{} not reached: {e}", target.url));
            return Attempt::Failed;
        }
    };
    let since = Instant::now();
    shared.log(
        "relay",
        &format!(
            "registered at {} as machine {}",
            target.url,
            machine.get(..12).unwrap_or(&machine)
        ),
    );
    let reason = serve(&mut ws, link, server_key, &mut stop).await;
    shared.log("relay", &format!("{} left: {reason}", target.url));
    if since.elapsed() >= STABLE {
        Attempt::Lost
    } else {
        Attempt::Failed
    }
}

async fn connect_and_register(target: &Target, key: &SigningKey) -> Result<(Ws, String), String> {
    let mut ws = timeout(STEP_TIMEOUT, connect(&target.url))
        .await
        .map_err(|_| "the connection timed out".to_string())??;
    let machine = register(&mut ws, target, key).await?;
    Ok((ws, machine))
}

async fn connect(url: &str) -> Result<Ws, String> {
    let endpoint = format!("{}{MACHINE_PATH}", url.trim_end_matches('/'));
    let uri: Uri = endpoint.parse().map_err(|e| format!("invalid URL: {e}"))?;
    let secure = uri.scheme_str() == Some("wss");
    let host = uri
        .host()
        .ok_or("the URL has no host")?
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string();
    let port = uri.port_u16().unwrap_or(if secure { 443 } else { 80 });
    let tcp = TcpStream::connect((host.as_str(), port))
        .await
        .map_err(|e| e.to_string())?;
    let _ = tcp.set_nodelay(true);
    let io: Box<dyn Io> = if secure {
        let name = rustls::pki_types::ServerName::try_from(host)
            .map_err(|e| format!("invalid host name: {e}"))?;
        let tls = TlsConnector::from(tls_config()?)
            .connect(name, tcp)
            .await
            .map_err(|e| format!("TLS: {e}"))?;
        Box::new(tls)
    } else {
        Box::new(tcp)
    };
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME))
        .max_frame_size(Some(MAX_FRAME));
    let (ws, _) = client_async_with_config(endpoint, io, Some(config))
        .await
        .map_err(|e| e.to_string())?;
    Ok(ws)
}

/// The TLS client configuration with the system's trusted roots, built once.
fn tls_config() -> Result<Arc<rustls::ClientConfig>, String> {
    static CONFIG: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    if let Some(config) = CONFIG.get() {
        return Ok(config.clone());
    }
    let mut roots = rustls::RootCertStore::empty();
    for cert in rustls_native_certs::load_native_certs().certs {
        let _ = roots.add(cert);
    }
    if roots.is_empty() {
        return Err("no trusted root certificate on this system".into());
    }
    // `ring` stays the provider: `aws-lc-rs` needs a C toolchain with cmake. rustls 0.23.48
    // deprecated its default set for lacking post-quantum key exchange.
    #[expect(
        deprecated,
        reason = "ring without post-quantum key exchange, see above"
    )]
    let provider = rustls::crypto::ring::default_provider();
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(CONFIG.get_or_init(|| Arc::new(config)).clone())
}

/// Answers the relay's challenge with the token and the signature; the machine id.
async fn register(ws: &mut Ws, target: &Target, key: &SigningKey) -> Result<String, String> {
    let RelayToMachine::Challenge { nonce } = next_control(ws).await? else {
        return Err("expected a challenge".into());
    };
    let nonce = hex::decode(nonce).map_err(|_| "invalid challenge")?;
    let register = MachineToRelay::Register {
        token: target.token.as_str().to_string(),
        public_key: hex::encode(key.verifying_key().to_bytes()),
        signature: hex::encode(key.sign(&signed_challenge(&nonce)).to_bytes()),
    };
    send(ws, control(&register)).await?;
    match next_control(ws).await? {
        RelayToMachine::Registered { machine } => Ok(machine),
        RelayToMachine::Error { reason } => Err(format!("refused: {reason}")),
        _ => Err("expected the registration".into()),
    }
}

/// The next control message of the registration, within [`STEP_TIMEOUT`].
async fn next_control(ws: &mut Ws) -> Result<RelayToMachine, String> {
    let read = async {
        loop {
            match ws.next().await {
                Some(Ok(Message::Text(text))) => {
                    return serde_json::from_str(&text).map_err(|_| "unexpected message".into());
                }
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                Some(Ok(_)) => return Err("unexpected message".to_string()),
                Some(Err(e)) => return Err(e.to_string()),
                None => return Err("closed by the relay".into()),
            }
        }
    };
    timeout(STEP_TIMEOUT, read)
        .await
        .map_err(|_| "the relay did not answer".to_string())?
}

fn control(message: &MachineToRelay) -> Message {
    Message::Text(
        serde_json::to_string(message)
            .expect("a control message serializes")
            .into(),
    )
}

async fn send(ws: &mut Ws, message: Message) -> Result<(), String> {
    timeout(IDLE_TIMEOUT, ws.send(message))
        .await
        .map_err(|_| "the relay takes nothing".to_string())?
        .map_err(|e| e.to_string())
}

async fn send_all(ws: &mut Ws, outs: Vec<Out>) -> Result<(), String> {
    for out in outs {
        let message = match out {
            Out::Frame(stream, payload) => Message::Binary(stream_frame(stream, &payload).into()),
            Out::Close(stream) => control(&MachineToRelay::Close { stream }),
        };
        send(ws, message).await?;
    }
    Ok(())
}

/// Carries the device streams; returns why the connection ended.
async fn serve(
    ws: &mut Ws,
    link: &DeviceLink,
    server_key: poimen_link::StaticKey,
    stop: &mut watch::Receiver<bool>,
) -> String {
    let (data_tx, mut data_rx) = mpsc::channel(DATA_QUEUE);
    let (ended_tx, mut ended_rx) = mpsc::unbounded_channel();
    let mut streams = Streams::new(link.clone(), server_key, data_tx, ended_tx);
    let mut last_seen = Instant::now();
    let mut heartbeat = tokio::time::interval_at(Instant::now() + HEARTBEAT, HEARTBEAT);
    heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        let deadline = streams.deadline();
        let outs = tokio::select! {
            incoming = ws.next() => {
                let message = match incoming {
                    Some(Ok(message)) => message,
                    Some(Err(e)) => return e.to_string(),
                    None => return "closed by the relay".into(),
                };
                last_seen = Instant::now();
                match message {
                    Message::Text(text) => match serde_json::from_str(&text) {
                        Ok(RelayToMachine::Open { stream, session }) => streams.open(stream, &session),
                        Ok(RelayToMachine::Close { stream }) => {
                            streams.closed_by_relay(stream);
                            Vec::new()
                        }
                        Ok(RelayToMachine::Error { reason }) => return format!("the relay ended it: {reason}"),
                        _ => return "unexpected message".into(),
                    },
                    Message::Binary(frame) => match split_stream_frame(&frame) {
                        Some((stream, payload)) => streams.receive(stream, payload),
                        None => Vec::new(),
                    },
                    Message::Close(_) => return "closed by the relay".into(),
                    Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => Vec::new(),
                }
            }
            Some(up) = data_rx.recv() => streams.up(up),
            Some(up) = ended_rx.recv() => streams.up(up),
            () = sleep_until(deadline.unwrap_or(last_seen)), if deadline.is_some() => streams.expire(),
            _ = heartbeat.tick() => {
                if last_seen.elapsed() >= IDLE_TIMEOUT {
                    return "no heartbeat from the relay".into();
                }
                if let Err(e) = send(ws, Message::Ping(Default::default())).await {
                    return e;
                }
                Vec::new()
            }
            _ = stop.changed() => {
                let _ = timeout(STEP_TIMEOUT, ws.close(None)).await;
                return "stopped".into();
            }
        };
        if let Err(e) = send_all(ws, outs).await {
            return e;
        }
    }
}
