//! The relay client of ADR 0037: one outward WebSocket to the relay the user configured
//! (`relay` in the user config, `poimen_core::relay`), kept while a device is paired or a pairing
//! offer is open, and only then.
//!
//! The async runtime stays in this module: one thread with a tokio current-thread runtime. A
//! supervisor reads the setting every [`POLL`] and holds at most one connection; a change of the
//! setting stops the running connection and waits for its end before the next one starts. The
//! connection reconnects with a backoff that never gives up (`keep_connected`).
//!
//! What runs on a connection (registration, device streams, the Noise session, the bridge to
//! `serve_requests`) is in `relay_client/connection.rs` and `relay_client/stream.rs`.

use std::fmt;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};
use std::thread;
use std::time::Duration;

use ed25519_dalek::SigningKey;
use poimen_core::relay::{self, Token};
use poimen_link::StaticKey;
use sha2::{Digest, Sha256};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use crate::{DeviceLink, Shared, now_millis};

mod connection;
mod stream;

/// How often the setting is read again; a change takes effect within this time.
const POLL: Duration = Duration::from_secs(2);
/// The first wait after a failed connection; it doubles up to [`MAX_BACKOFF`].
const FIRST_BACKOFF: Duration = Duration::from_secs(1);
/// The longest wait between two attempts: the client tries at least this often, forever.
const MAX_BACKOFF: Duration = Duration::from_secs(60);
/// A registration that held this long starts the backoff over.
const STABLE: Duration = Duration::from_secs(30);
/// The context of the Ed25519 key a machine proves to the relay, derived from the server key.
const MACHINE_KEY_CONTEXT: &[u8] = b"poimen relay machine key v1\0";

/// Where to connect, and with what token. Its `Debug` never shows the token.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) url: String,
    pub(crate) token: Token,
}

impl fmt::Debug for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Target").field("url", &self.url).finish()
    }
}

/// Starts the relay client's thread; without a home there is no user config and so no relay.
pub(crate) fn spawn(shared: &Arc<Shared>) {
    let Some(home) = shared.home.clone() else {
        return;
    };
    let weak = Arc::downgrade(shared);
    let started = thread::Builder::new()
        .name("relay-client".into())
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            match runtime {
                Ok(runtime) => runtime.block_on(supervise(weak, home)),
                Err(e) => {
                    if let Some(shared) = weak.upgrade() {
                        shared.log("relay", &format!("no runtime, the relay is off: {e}"));
                    }
                }
            }
        });
    if let Err(e) = started {
        shared.log("relay", &format!("no thread, the relay is off: {e}"));
    }
}

/// The Ed25519 key the machine proves to the relay: derived from the server's static key, so
/// the server keeps one secret and the machine id stays the same as long as that key does.
pub(crate) fn machine_key(server_key: &StaticKey) -> SigningKey {
    let seed: [u8; 32] = Sha256::new()
        .chain_update(MACHINE_KEY_CONTEXT)
        .chain_update(server_key.private_bytes())
        .finalize()
        .into();
    SigningKey::from_bytes(&seed)
}

/// The id under which a server with `server_key` registers at a relay.
pub(crate) fn machine_id(server_key: &StaticKey) -> String {
    poimen_relay::wire::machine_id(&machine_key(server_key).verifying_key().to_bytes())
}

impl DeviceLink {
    /// The id under which this server registers at a relay; a device connects to it there.
    pub fn relay_machine_id(&self) -> std::io::Result<String> {
        Ok(machine_id(&self.shared.devices.server_key()?))
    }
}

/// What the setting asks for now.
#[derive(Debug, PartialEq, Eq)]
enum Wanted {
    /// The config could not be read or parsed (half-edited): keep what runs.
    Keep,
    Off,
    On(Target),
}

/// The decision of one poll: `text` is the user config (`None`: no file), `peers` whether a
/// device is paired or an offer open. A problem goes to `note`, which logs it once.
fn wanted(text: Option<&str>, home: &Path, peers: bool, note: &mut dyn FnMut(String)) -> Wanted {
    let Some(text) = text else {
        return Wanted::Off;
    };
    let Ok(root) = poimen_core::jsonc::from_str::<serde_json::Value>(text) else {
        return Wanted::Keep;
    };
    let mut warnings = Vec::new();
    let setting = relay::from_root(&root, home, &mut warnings);
    for warning in warnings {
        note(warning);
    }
    let Some(setting) = setting else {
        return Wanted::Off;
    };
    if !peers {
        return Wanted::Off;
    }
    match relay::read_token(&setting.token_file) {
        Ok(token) => Wanted::On(Target {
            url: setting.url,
            token,
        }),
        Err(e) => {
            note(format!("no access token, the relay is off: {e}"));
            Wanted::Off
        }
    }
}

/// At most one running connection: a new one starts only after the old one ended.
struct Slot<T> {
    running: Option<(T, watch::Sender<bool>, JoinHandle<()>)>,
}

impl<T: PartialEq> Slot<T> {
    fn new() -> Self {
        Self { running: None }
    }

    /// Runs `start` for `want` unless it runs already; stops and awaits what ran before.
    async fn set<F, Fut>(&mut self, want: Option<T>, start: F)
    where
        F: FnOnce(&T, watch::Receiver<bool>) -> Fut,
        Fut: Future<Output = ()> + 'static,
    {
        if self.running.as_ref().map(|(t, _, _)| t) == want.as_ref() {
            return;
        }
        if let Some((_, stop, task)) = self.running.take() {
            let _ = stop.send(true);
            let _ = task.await;
        }
        if let Some(target) = want {
            let (stop, stopped) = watch::channel(false);
            let task = tokio::task::spawn_local(start(&target, stopped));
            self.running = Some((target, stop, task));
        }
    }
}

/// Reads the setting every [`POLL`] and keeps the connection it asks for, until the server is
/// gone or shut down.
async fn supervise(shared: Weak<Shared>, home: PathBuf) {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async move {
            let config = poimen_core::settings::config_path(&home);
            let mut slot = Slot::new();
            let mut last_note = None;
            loop {
                let Some(server) = shared.upgrade() else {
                    break;
                };
                if server.stopped.load(Ordering::SeqCst)
                    || server.shutting_down.load(Ordering::SeqCst)
                {
                    break;
                }
                let text = match std::fs::read_to_string(&config) {
                    Ok(text) => Some(text),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                    Err(_) => {
                        drop(server);
                        tokio::time::sleep(POLL).await;
                        continue;
                    }
                };
                let peers = server.devices.wants_relay(now_millis());
                let mut note = |message: String| {
                    if last_note.as_ref() != Some(&message) {
                        server.log("relay", &message);
                        last_note = Some(message);
                    }
                };
                let want = match wanted(text.as_deref(), &home, peers, &mut note) {
                    Wanted::Keep => None,
                    Wanted::Off => Some(None),
                    Wanted::On(target) => {
                        // A problem that comes back after a fix is logged again.
                        last_note = None;
                        Some(Some(target))
                    }
                };
                if let Some(want) = want {
                    let link = DeviceLink {
                        shared: Arc::clone(&server),
                    };
                    slot.set(want, |target, stop| {
                        let target = target.clone();
                        async move {
                            keep_connected(|stop| connection::run(&target, &link, stop), stop).await
                        }
                    })
                    .await;
                }
                drop(server);
                tokio::time::sleep(POLL).await;
            }
            slot.set(None, |_, _| async {}).await;
        })
        .await;
}

/// How one attempt ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Attempt {
    /// Not registered, or registered for less than [`STABLE`].
    Failed,
    /// Registered for at least [`STABLE`], then lost.
    Lost,
}

/// The waits between attempts: doubling from [`FIRST_BACKOFF`] up to [`MAX_BACKOFF`].
struct Backoff {
    next: Duration,
}

impl Backoff {
    fn new() -> Self {
        Self {
            next: FIRST_BACKOFF,
        }
    }

    fn wait(&mut self) -> Duration {
        let wait = self.next;
        self.next = (self.next * 2).min(MAX_BACKOFF);
        wait
    }
}

/// Runs `attempt` again and again until `stop` turns true or its sender is gone; never gives up
/// on failures. A stable registration that was lost starts the backoff over.
async fn keep_connected<F, Fut>(mut attempt: F, mut stop: watch::Receiver<bool>)
where
    F: FnMut(watch::Receiver<bool>) -> Fut,
    Fut: Future<Output = Attempt>,
{
    let mut backoff = Backoff::new();
    loop {
        if *stop.borrow() {
            return;
        }
        if attempt(stop.clone()).await == Attempt::Lost {
            backoff = Backoff::new();
        }
        if *stop.borrow() {
            return;
        }
        let wait = backoff.wait();
        tokio::select! {
            () = tokio::time::sleep_until(Instant::now() + wait) => {}
            changed = stop.changed() => {
                if changed.is_err() || *stop.borrow() {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "relay_client_tests.rs"]
mod tests;
