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
    /// The most open connections in all; it stays below the usual limit of 1024 open files.
    pub max_connections: usize,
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
            max_connections: 512,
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
    open: Mutex<Open>,
}

/// The open connections, in all and by address.
#[derive(Default)]
struct Open {
    total: usize,
    per_ip: HashMap<IpAddr, usize>,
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

    /// Counts a connection of `ip`, or refuses it when `ip` or the relay has too many.
    fn admit(self: &Arc<Self>, ip: IpAddr) -> Result<Slot, &'static str> {
        let mut open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        if open.total >= self.config.max_connections {
            return Err("too many in all");
        }
        let count = open.per_ip.entry(ip).or_insert(0);
        if *count >= self.config.max_connections_per_ip {
            return Err("too many from one address");
        }
        *count += 1;
        open.total += 1;
        Ok(Slot {
            relay: self.clone(),
            ip,
        })
    }
}

/// One counted connection; dropping it frees the slot.
struct Slot {
    relay: Arc<Relay>,
    ip: IpAddr,
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut open = self.relay.open.lock().unwrap_or_else(|e| e.into_inner());
        open.total -= 1;
        if let Some(count) = open.per_ip.get_mut(&self.ip) {
            *count -= 1;
            if *count == 0 {
                open.per_ip.remove(&self.ip);
            }
        }
    }
}

/// How long the relay waits after a failed `accept`. Out of file descriptors every further one
/// fails at once, until a connection ends.
const ACCEPT_PAUSE: Duration = Duration::from_secs(1);

/// The next connection of `accept`, however often it fails before.
async fn accepted<T, F: Future<Output = io::Result<T>>>(accept: impl Fn() -> F, log: &Log) -> T {
    loop {
        match accept().await {
            Ok(accepted) => return accepted,
            // Only that client is gone; a pause would let it hold up the others.
            Err(e) if e.kind() == io::ErrorKind::ConnectionAborted => {}
            Err(e) => {
                log.line(&format!("accept failed: {e}"));
                tokio::time::sleep(ACCEPT_PAUSE).await;
            }
        }
    }
}

/// Accepts connections on `listener` until the task is dropped.
pub async fn serve(listener: TcpListener, config: Config, log: Log) -> io::Result<()> {
    let relay = Arc::new(Relay {
        token_digest: Sha256::digest(config.token.as_bytes()).into(),
        machines: machine::Registry::default(),
        open: Mutex::default(),
        log,
        config,
    });
    let tls = relay.config.tls.clone().map(TlsAcceptor::from);
    loop {
        let (stream, peer) = accepted(|| listener.accept(), &relay.log).await;
        let slot = match relay.admit(peer.ip()) {
            Ok(slot) => slot,
            Err(reason) => {
                relay.log.line(&format!("refused a connection: {reason}"));
                continue;
            }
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

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[tokio::test(start_paused = true)]
    async fn a_failing_accept_is_not_retried_in_a_busy_loop() {
        let calls = Cell::new(0);
        let failing = || {
            calls.set(calls.get() + 1);
            // Yields as a real accept does, so the limit below can end a busy loop.
            async {
                tokio::task::yield_now().await;
                assert!(calls.get() < 100, "a busy loop");
                Err::<(), _>(io::Error::other("too many open files"))
            }
        };
        let log = Log::to(io::sink());
        let waited =
            tokio::time::timeout(Duration::from_millis(9500), accepted(failing, &log)).await;
        assert!(waited.is_err());
        assert_eq!(calls.get(), 10);
    }

    #[tokio::test(start_paused = true)]
    async fn an_aborted_connection_does_not_delay_the_next() {
        let calls = Cell::new(0);
        let start = tokio::time::Instant::now();
        let accept = || {
            calls.set(calls.get() + 1);
            let first = calls.get() == 1;
            async move {
                if first {
                    return Err(io::ErrorKind::ConnectionAborted.into());
                }
                Ok(7)
            }
        };
        assert_eq!(accepted(accept, &Log::to(io::sink())).await, 7);
        assert_eq!(start.elapsed(), Duration::ZERO);
    }
}
