//! The state of the phone app without the Tauri shell: the device key, the paired machines, the
//! pairings under way and one connection loop per machine. The commands of `lib.rs` call it.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use poimen_link::{KeyError, PairingOffer, StaticKey};
use serde::Serialize;
use tokio::task::JoinHandle;

use crate::backoff::Backoff;
use crate::keystore::DeviceKeyStore;
use crate::link::{RelayDial, Report, Status, Timing, supervise};
use crate::machine_conn::Data;
use crate::machines::{MachineBook, PairedMachine};
use crate::pairing::{await_confirmation, pair};
use crate::replay::Replay;

/// How often a reached machine's `lastSeen` is written at most, in milliseconds.
const SEEN_WRITE_MS: u64 = 60_000;

/// A paired machine and its connection, as the app lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineView {
    pub machine_id: String,
    pub name: String,
    pub relay_url: String,
    pub last_seen: Option<u64>,
    pub status: Status,
}

/// A list or an event of one machine, for the views.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineData {
    pub machine_id: String,
    #[serde(flatten)]
    pub data: Data,
}

/// A pairing that reached its check code and waits for the user on the machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairStarted {
    pub offer_id: String,
    pub machine_id: String,
    pub check_code: String,
    pub expires_at: u64,
}

/// How a pairing ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PairOutcome {
    /// The machine accepted a session: the user confirmed.
    Confirmed,
    /// The offer ended without a confirmation, or the user refused.
    Refused,
}

pub struct App {
    keys: Arc<dyn DeviceKeyStore>,
    book: Mutex<MachineBook>,
    statuses: Mutex<HashMap<String, Status>>,
    /// When each machine last answered in this run; the book keeps it only once a minute.
    seen: Mutex<HashMap<String, u64>>,
    replays: Mutex<HashMap<String, Replay>>,
    offers: Mutex<HashMap<String, PairingOffer>>,
    loops: Mutex<HashMap<String, JoinHandle<()>>>,
    timing: Timing,
    /// Called after a machine was added or its status changed.
    changed: Box<dyn Fn() + Send + Sync>,
    /// Called with every list and event of a machine.
    data: Box<dyn Fn(MachineData) + Send + Sync>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

impl App {
    /// The app with the machines of the book at `book_path`; no connection runs before
    /// [`App::start`].
    pub fn new(
        book_path: &Path,
        keys: Arc<dyn DeviceKeyStore>,
        timing: Timing,
        changed: impl Fn() + Send + Sync + 'static,
        data: impl Fn(MachineData) + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            keys,
            book: Mutex::new(MachineBook::load(book_path)),
            statuses: Mutex::default(),
            seen: Mutex::default(),
            replays: Mutex::default(),
            offers: Mutex::default(),
            loops: Mutex::default(),
            timing,
            changed: Box::new(changed),
            data: Box::new(data),
        })
    }

    /// Starts the connection loop of every paired machine; call it on the runtime. A key store
    /// that fails to answer (the Keystore is busy, the Keychain is locked) is asked again after a
    /// growing delay, and the machines show the error meanwhile. Without a readable key no
    /// key is made: the machines are marked to pair again, and the next pairing makes the key.
    pub async fn start(self: &Arc<Self>) {
        let mut backoff = Backoff::new(self.timing.first_retry, self.timing.max_retry);
        let key = loop {
            match self.keys(|keys| keys.stored_key()).await {
                Ok(key) => break key,
                Err(e) => {
                    let delay = backoff.next_delay();
                    self.set_all(&Status::Waiting {
                        error: e,
                        retry_in_ms: u64::try_from(delay.as_millis()).unwrap_or(u64::MAX),
                    });
                    tokio::time::sleep(delay).await;
                }
            }
        };
        let machines = lock(&self.book).machines().to_vec();
        match key {
            Some(key) => {
                for machine in machines {
                    self.connect(machine, key.clone());
                }
            }
            None => self.set_all(&Status::PairAgain),
        }
    }

    /// Calls the key store on a thread of the blocking pool: the platform's store may take its
    /// time, and a runtime worker must not wait for it.
    async fn keys<T: Send + 'static>(
        &self,
        call: impl FnOnce(&dyn DeviceKeyStore) -> Result<T, KeyError> + Send + 'static,
    ) -> Result<T, String> {
        let keys = self.keys.clone();
        tokio::task::spawn_blocking(move || call(&*keys))
            .await
            .map_err(|_| "the device key store stopped".to_owned())?
            .map_err(|e| match e {
                // The key store's own texts say what failed.
                KeyError::Crypto(text) => text,
                other => other.to_string(),
            })
    }

    /// Sets the status of every machine that has no connection loop.
    fn set_all(&self, status: &Status) {
        let loops = lock(&self.loops);
        let mut statuses = lock(&self.statuses);
        for machine in lock(&self.book).machines() {
            if !loops.contains_key(&machine.machine_id) {
                statuses.insert(machine.machine_id.clone(), status.clone());
            }
        }
        drop((statuses, loops));
        (self.changed)();
    }

    /// The paired machines with the state of their connection.
    pub fn machines(&self) -> Vec<MachineView> {
        let statuses = lock(&self.statuses);
        let seen = lock(&self.seen);
        lock(&self.book)
            .machines()
            .iter()
            .map(|m| MachineView {
                machine_id: m.machine_id.clone(),
                name: m.name.clone(),
                relay_url: m.relay_url.clone(),
                last_seen: m.last_seen.max(seen.get(&m.machine_id).copied()),
                status: statuses
                    .get(&m.machine_id)
                    .cloned()
                    .unwrap_or(Status::Connecting),
            })
            .collect()
    }

    /// The lists and status events of every machine that bring a view, which starts listening
    /// after they were sent, to the state the views got.
    pub fn machine_data(&self) -> Vec<MachineData> {
        lock(&self.replays)
            .iter()
            .flat_map(|(machine_id, replay)| {
                replay.data().into_iter().map(|data| MachineData {
                    machine_id: machine_id.clone(),
                    data,
                })
            })
            .collect()
    }

    /// Pairs with the offer of `uri` (scanned or pasted) under `device_name`: the check code to
    /// compare with the one the machine shows.
    pub async fn pair_start(&self, uri: &str, device_name: &str) -> Result<PairStarted, String> {
        let offer = PairingOffer::parse(uri).map_err(|e| e.to_string())?;
        let key = self.keys(|keys| keys.device_key()).await?;
        let code = pair(&offer, &key, device_name, now_ms())
            .await
            .map_err(|e| e.to_string())?;
        let started = PairStarted {
            offer_id: offer.offer_id.clone(),
            machine_id: offer.machine_id.clone(),
            check_code: code.to_string(),
            expires_at: offer.expires_at,
        };
        lock(&self.offers).insert(offer.offer_id.clone(), offer);
        Ok(started)
    }

    /// Waits until the user confirmed the pairing of `offer_id` on the machine, then keeps the
    /// machine and connects to it; refused when the offer ends first.
    pub async fn pair_wait(self: &Arc<Self>, offer_id: &str) -> Result<PairOutcome, String> {
        let offer = lock(&self.offers)
            .remove(offer_id)
            .ok_or_else(|| format!("no pairing {offer_id} is under way"))?;
        let key = self.keys(|keys| keys.device_key()).await?;
        let machine = PairedMachine::from_offer(&offer);
        if await_confirmation(&machine, &key, offer.expires_at, now_ms)
            .await
            .is_err()
        {
            return Ok(PairOutcome::Refused);
        }
        lock(&self.book)
            .add(machine.clone())
            .map_err(|e| format!("the machine could not be saved: {e}"))?;
        self.connect(machine, key);
        Ok(PairOutcome::Confirmed)
    }

    /// Runs the connection loop of `machine`, replacing one that runs already.
    fn connect(self: &Arc<Self>, machine: PairedMachine, key: StaticKey) {
        let id = machine.machine_id.clone();
        let app = Arc::downgrade(self);
        let reported = id.clone();
        let mut written = 0u64;
        let task = tokio::spawn(supervise(
            RelayDial { machine, key },
            self.timing,
            move |report| {
                let Some(app) = app.upgrade() else { return };
                match report {
                    Report::Status(status) => {
                        lock(&app.statuses).insert(reported.clone(), status);
                        (app.changed)();
                    }
                    Report::Seen => {
                        let now = now_ms();
                        lock(&app.seen).insert(reported.clone(), now);
                        if now.saturating_sub(written) >= SEEN_WRITE_MS {
                            written = now;
                            let _ = lock(&app.book).seen(&reported, now);
                        }
                    }
                    Report::Data(data) => {
                        lock(&app.replays)
                            .entry(reported.clone())
                            .or_default()
                            .record(&data);
                        (app.data)(MachineData {
                            machine_id: reported.clone(),
                            data,
                        });
                    }
                }
            },
        ));
        if let Some(old) = lock(&self.loops).insert(id, task) {
            old.abort();
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        for (_, task) in lock(&self.loops).drain() {
            task.abort();
        }
    }
}

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;
