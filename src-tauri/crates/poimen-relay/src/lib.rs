//! poimen-relay joins the outbound connections of a machine and of its devices (ADR 0037).
//!
//! It sees only ciphertext: payloads pass unchanged and are never logged.
//! It keeps no state on disk; registrations live as long as the machine's connection.
//! The wire format is in [`wire`].

mod connection;
mod log;
mod machine;
pub mod wire;

use std::collections::HashMap;
use std::io;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls;

pub use log::Log;

/// What a relay is run with.
#[derive(Clone)]
pub struct Config {
    /// The access token a machine has to present to register.
    pub token: String,
    /// The largest payload of one frame, in bytes.
    pub max_frame_bytes: usize,
    /// The most open connections from one IP address.
    pub max_connections_per_ip: usize,
    /// How often the relay pings each connection.
    pub heartbeat_interval: Duration,
    /// A connection from which nothing arrived for this long is closed.
    pub idle_timeout: Duration,
    /// TLS terminated by the relay; `None` when a reverse proxy terminates it.
    pub tls: Option<Arc<rustls::ServerConfig>>,
}

impl Config {
    /// The defaults for everything but the token and TLS.
    pub fn new(token: impl Into<String>) -> Self {
        Self {
            token: token.into(),
            max_frame_bytes: 1024 * 1024,
            max_connections_per_ip: 32,
            heartbeat_interval: Duration::from_secs(20),
            idle_timeout: Duration::from_secs(60),
            tls: None,
        }
    }
}

/// Builds a TLS configuration from a PEM certificate chain and a PEM private key.
pub fn tls_config(
    cert_pem: &std::path::Path,
    key_pem: &std::path::Path,
) -> io::Result<Arc<rustls::ServerConfig>> {
    use rustls_pki_types::pem::PemObject;
    use rustls_pki_types::{CertificateDer, PrivateKeyDer};
    let invalid =
        |e: rustls_pki_types::pem::Error| io::Error::new(io::ErrorKind::InvalidData, e.to_string());
    let certs = CertificateDer::pem_file_iter(cert_pem)
        .map_err(invalid)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(invalid)?;
    let key = PrivateKeyDer::from_pem_file(key_pem).map_err(invalid)?;
    // `ring` stays the provider: `aws-lc-rs` needs a C toolchain with cmake. rustls 0.23.48
    // deprecated its default set for lacking post-quantum key exchange.
    #[expect(
        deprecated,
        reason = "ring without post-quantum key exchange, see above"
    )]
    let provider = rustls::crypto::ring::default_provider();
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .and_then(|b| b.with_no_client_auth().with_single_cert(certs, key))
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    Ok(Arc::new(config))
}

/// State shared by all connections of one relay.
struct Relay {
    config: Config,
    token_digest: [u8; 32],
    log: Log,
    machines: machine::Registry,
    per_ip: Mutex<HashMap<IpAddr, usize>>,
}

impl Relay {
    /// Compares digests, so the time taken does not depend on how much of the token matched.
    fn token_matches(&self, token: &str) -> bool {
        let digest: [u8; 32] = Sha256::digest(token.as_bytes()).into();
        digest
            .iter()
            .zip(self.token_digest)
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
    }

    /// Counts a connection of `ip`, or refuses it when `ip` has too many.
    fn admit(self: &Arc<Self>, ip: IpAddr) -> Option<IpSlot> {
        let mut per_ip = self.per_ip.lock().unwrap_or_else(|e| e.into_inner());
        let count = per_ip.entry(ip).or_insert(0);
        if *count >= self.config.max_connections_per_ip {
            return None;
        }
        *count += 1;
        Some(IpSlot {
            relay: self.clone(),
            ip,
        })
    }
}

/// One counted connection of an IP address; dropping it frees the slot.
struct IpSlot {
    relay: Arc<Relay>,
    ip: IpAddr,
}

impl Drop for IpSlot {
    fn drop(&mut self) {
        let mut per_ip = self.relay.per_ip.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(count) = per_ip.get_mut(&self.ip) {
            *count -= 1;
            if *count == 0 {
                per_ip.remove(&self.ip);
            }
        }
    }
}

/// Accepts connections on `listener` until the task is dropped.
pub async fn serve(listener: TcpListener, config: Config, log: Log) -> io::Result<()> {
    let relay = Arc::new(Relay {
        token_digest: Sha256::digest(config.token.as_bytes()).into(),
        machines: machine::Registry::default(),
        per_ip: Mutex::new(HashMap::new()),
        log,
        config,
    });
    let tls = relay.config.tls.clone().map(TlsAcceptor::from);
    loop {
        let (stream, peer) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(e) => {
                relay.log.line(&format!("accept failed: {e}"));
                continue;
            }
        };
        let Some(slot) = relay.admit(peer.ip()) else {
            relay
                .log
                .line("refused a connection: too many from one address");
            continue;
        };
        let relay = relay.clone();
        let tls = tls.clone();
        tokio::spawn(async move {
            let _slot = slot;
            match tls {
                Some(acceptor) => {
                    let handshake =
                        tokio::time::timeout(relay.config.idle_timeout, acceptor.accept(stream))
                            .await;
                    match handshake {
                        Ok(Ok(stream)) => connection::run(relay, stream).await,
                        Ok(Err(e)) => relay.log.line(&format!("TLS handshake failed: {e}")),
                        Err(_) => relay.log.line("TLS handshake timed out"),
                    }
                }
                None => connection::run(relay, stream).await,
            }
        });
    }
}
