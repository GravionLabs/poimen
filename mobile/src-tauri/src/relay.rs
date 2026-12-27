//! The device's connection to the relay (`poimen_relay::wire`): a WebSocket to `/v1/device`, TLS
//! for `wss://`, then `connect` with the machine id and a session id. After `connected` every
//! binary frame is a payload of the machine, passed unchanged by the relay.

use std::fmt;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use poimen_relay::wire::{DEVICE_PATH, DeviceToRelay, RelayToDevice};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_rustls::{TlsConnector, rustls};
use tokio_tungstenite::tungstenite::http::Uri;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{Bytes, Message};
use tokio_tungstenite::{WebSocketStream, client_async_with_config};

/// How long one step of a connection (TCP, TLS, WebSocket, the relay's answer) may take.
pub const STEP_TIMEOUT: Duration = Duration::from_secs(15);
/// The largest frame accepted, the relay's default limit.
const MAX_FRAME: usize = 1024 * 1024;

/// The byte stream under the WebSocket: TCP, or TLS over TCP.
pub trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

/// A device's WebSocket to the relay.
pub type Ws = WebSocketStream<Box<dyn Io>>;

/// Why the phone could not reach a machine, or lost it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkError {
    /// No connection to the relay: the network, the URL, TLS.
    Connect(String),
    /// The relay refused, with its reason ("unknown machine" while the machine is away).
    Refused(String),
    /// The connection ended.
    Closed,
    /// The machine's stream was closed before its first answer to a new session: it does not
    /// accept the device's key (the server gives no reason), or cannot take the session.
    Unanswered,
    /// A step took longer than [`STEP_TIMEOUT`].
    Timeout,
    /// The session or pairing handshake failed, or a message did not decrypt.
    Handshake(String),
    /// The machine answered something that is not the protocol.
    Protocol(String),
    /// The machine refused a request, with its reason.
    Machine(String),
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connect(e) => write!(f, "could not reach the relay: {e}"),
            Self::Refused(reason) => write!(f, "the relay refused: {reason}"),
            Self::Closed => f.write_str("the connection ended"),
            Self::Unanswered => f.write_str("the machine closed the session without an answer"),
            Self::Timeout => f.write_str("the connection timed out"),
            Self::Handshake(e) => f.write_str(e),
            Self::Protocol(e) => write!(f, "unexpected answer: {e}"),
            Self::Machine(reason) => write!(f, "the machine refused: {reason}"),
        }
    }
}

impl std::error::Error for LinkError {}

/// Connects to `relay_url` as a device of `machine` with the session id `session`.
pub async fn connect(relay_url: &str, machine: &str, session: &str) -> Result<Ws, LinkError> {
    let mut ws = timeout(STEP_TIMEOUT, open(relay_url))
        .await
        .map_err(|_| LinkError::Timeout)??;
    let hello = DeviceToRelay::Connect {
        machine: machine.to_string(),
        session: session.to_string(),
    };
    let text = serde_json::to_string(&hello).map_err(|e| LinkError::Protocol(e.to_string()))?;
    send(&mut ws, Message::Text(text.into())).await?;
    let answer = loop {
        match timeout(STEP_TIMEOUT, ws.next()).await {
            Err(_) => return Err(LinkError::Timeout),
            Ok(Some(Ok(Message::Text(text)))) => break text,
            Ok(Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_)))) => continue,
            Ok(_) => return Err(LinkError::Closed),
        }
    };
    match serde_json::from_str(&answer) {
        Ok(RelayToDevice::Connected) => Ok(ws),
        Ok(RelayToDevice::Error { reason }) => Err(LinkError::Refused(reason)),
        Err(_) => Err(LinkError::Protocol("not an answer of the relay".into())),
    }
}

/// Sends one binary frame.
pub async fn send_binary(ws: &mut Ws, payload: Vec<u8>) -> Result<(), LinkError> {
    send(ws, Message::Binary(payload.into())).await
}

/// The next binary frame; `None` when the connection ended (or the relay sent text, which it
/// only does to refuse).
pub async fn next_binary(ws: &mut Ws) -> Option<Bytes> {
    loop {
        if let Some(payload) = next_frame(ws).await? {
            return Some(payload);
        }
    }
}

/// The next frame: `Some(None)` for a ping or pong, a sign of life only; `None` as in
/// [`next_binary`].
pub async fn next_frame(ws: &mut Ws) -> Option<Option<Bytes>> {
    match ws.next().await? {
        Ok(Message::Binary(payload)) => Some(Some(payload)),
        Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_)) => Some(None),
        Ok(Message::Text(_) | Message::Close(_)) | Err(_) => None,
    }
}

/// The machine's answer to the first message of a session. The relay closes the WebSocket in
/// order when the machine closed the stream ([`LinkError::Unanswered`]); a connection that broke
/// is [`LinkError::Closed`].
pub async fn first_answer(ws: &mut Ws) -> Result<Bytes, LinkError> {
    loop {
        match ws.next().await {
            Some(Ok(Message::Binary(payload))) => return Ok(payload),
            Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_))) => {}
            Some(Ok(Message::Close(_))) => return Err(LinkError::Unanswered),
            Some(Ok(Message::Text(_)) | Err(_)) | None => return Err(LinkError::Closed),
        }
    }
}

/// Sends a WebSocket ping, which the relay answers itself.
pub async fn send_ping(ws: &mut Ws) -> Result<(), LinkError> {
    send(ws, Message::Ping(Bytes::new())).await
}

async fn send(ws: &mut Ws, message: Message) -> Result<(), LinkError> {
    match timeout(STEP_TIMEOUT, ws.send(message)).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(_)) => Err(LinkError::Closed),
        Err(_) => Err(LinkError::Timeout),
    }
}

async fn open(relay_url: &str) -> Result<Ws, LinkError> {
    let endpoint = format!("{}{DEVICE_PATH}", relay_url.trim_end_matches('/'));
    let uri: Uri = endpoint
        .parse()
        .map_err(|e| LinkError::Connect(format!("invalid URL: {e}")))?;
    let secure = match uri.scheme_str() {
        Some("wss") => true,
        Some("ws") => false,
        _ => return Err(LinkError::Connect("the URL is not ws:// or wss://".into())),
    };
    let host = uri
        .host()
        .ok_or_else(|| LinkError::Connect("the URL has no host".into()))?
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string();
    let port = uri.port_u16().unwrap_or(if secure { 443 } else { 80 });
    let tcp = TcpStream::connect((host.as_str(), port))
        .await
        .map_err(|e| LinkError::Connect(e.to_string()))?;
    let _ = tcp.set_nodelay(true);
    let io: Box<dyn Io> = if secure {
        let name = rustls::pki_types::ServerName::try_from(host)
            .map_err(|e| LinkError::Connect(format!("invalid host name: {e}")))?;
        let tls = TlsConnector::from(tls_config()?)
            .connect(name, tcp)
            .await
            .map_err(|e| LinkError::Connect(format!("TLS: {e}")))?;
        Box::new(tls)
    } else {
        Box::new(tcp)
    };
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME))
        .max_frame_size(Some(MAX_FRAME));
    let (ws, _) = client_async_with_config(endpoint, io, Some(config))
        .await
        .map_err(|e| LinkError::Connect(e.to_string()))?;
    Ok(ws)
}

/// The TLS client configuration with Mozilla's roots, built once.
fn tls_config() -> Result<Arc<rustls::ClientConfig>, LinkError> {
    static CONFIG: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    if let Some(config) = CONFIG.get() {
        return Ok(config.clone());
    }
    let mut roots = rustls::RootCertStore::empty();
    roots.add_parsable_certificates(webpki_root_certs::TLS_SERVER_ROOT_CERTS.iter().cloned());
    // `ring` stays the provider: `aws-lc-rs` needs a C toolchain with cmake. rustls 0.23.48
    // deprecated its default set for lacking post-quantum key exchange.
    #[expect(
        deprecated,
        reason = "ring without post-quantum key exchange, see above"
    )]
    let provider = rustls::crypto::ring::default_provider();
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .map_err(|e| LinkError::Connect(e.to_string()))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(CONFIG.get_or_init(|| Arc::new(config)).clone())
}
