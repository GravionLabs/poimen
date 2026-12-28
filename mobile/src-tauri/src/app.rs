//! The state of the phone app without the Tauri shell: the device key, the paired machines, the
//! pairings under way and one connection loop per machine. The commands of `lib.rs` call it.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use poimen_link::{KeyError, PairingOffer, StaticKey};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;

use crate::alerts::{Alert, Watch};
use crate::backoff::Backoff;
use crate::keystore::DeviceKeyStore;
use crate::link::{RelayDial, Report, Status, Timing, supervise};
use crate::machine_conn::{CALLS, Call, CallError, CallReply, Data};
use crate::machines::{MachineBook, PairedMachine};
use crate::pairing::{await_confirmation, pair};
use crate::relay::STEP_TIMEOUT;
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
    /// When the next attempt comes while the status is [`Status::Waiting`], in milliseconds since
    /// the epoch: a point in time, so that a list read later does not restart the countdown.
    pub retry_at: Option<u64>,
    /// How many connections to the machine opened in this run, `0` before the first: what the
    /// views learned on one connection (a refused approval) ends with it, also on a reconnect
    /// they never saw a status of.
    pub connection: u64,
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

/// The status of a machine and when it was reported, in milliseconds since the epoch.
struct Reported {
    status: Status,
    at: u64,
}

impl Reported {
    fn now(status: Status) -> Self {
        Self {
            status,
            at: now_ms(),
        }
    }

    fn retry_at(&self) -> Option<u64> {
        match self.status {
            Status::Waiting { retry_in_ms, .. } => Some(self.at.saturating_add(retry_in_ms)),
            _ => None,
        }
    }
}

/// A pairing under way, from the start of its handshake until it is confirmed, over or cancelled.
struct Pairing {
    /// The offer once the check code is known, until [`App::pair_wait`] takes it.
    offer: Option<PairingOffer>,
    /// Held only here: dropping the entry closes the channel, which ends the step that runs.
    alive: watch::Sender<()>,
}

/// The error of a pairing step that [`App::pair_cancel`] ended.
const CANCELLED: &str = "the pairing was cancelled";

/// The connection loop of a machine.
struct Loop {
    task: JoinHandle<()>,
    /// Held while a report of the loop is taken; `false` once the loop was ended, so a report
    /// under way on another thread brings back nothing of a removed machine.
    live: Arc<Mutex<bool>>,
}

impl Loop {
    /// Ends the loop; returns once no report of it is under way.
    fn end(self) {
        self.task.abort();
        *lock(&self.live) = false;
    }
}

pub struct App {
    keys: Arc<dyn DeviceKeyStore>,
    book: Mutex<MachineBook>,
    statuses: Mutex<HashMap<String, Reported>>,
    /// The connections each machine opened in this run; outlives a replaced loop.
    connections: Mutex<HashMap<String, u64>>,
    /// When each machine last answered in this run; the book keeps it only once a minute.
    seen: Mutex<HashMap<String, u64>>,
    replays: Mutex<HashMap<String, Replay>>,
    /// The pairings under way by offer id.
    pairings: Mutex<HashMap<String, Pairing>>,
    /// Also held while a loop is started or a machine removed, so that a removed machine never
    /// gets a loop.
    loops: Mutex<HashMap<String, Loop>>,
    /// Where the views' calls to each machine's loop go.
    calls: Mutex<HashMap<String, mpsc::UnboundedSender<Call>>>,
    timing: Timing,
    /// Called after a machine was added or removed, or its status changed.
    changed: Box<dyn Fn() + Send + Sync>,
    /// Called with every list and event of a machine.
    data: Box<dyn Fn(MachineData) + Send + Sync>,
    /// What the phone knows of the agents, to notify a transition once.
    watch: Mutex<Watch>,
    /// Whether the app is shown: then the list shows a status and no notification is made.
    foreground: AtomicBool,
    /// Shows a notification; none is shown before it is set.
    alert: OnceLock<Box<dyn Fn(Alert) + Send + Sync>>,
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

/// Whether the pairing of `held` is still under way; ask with the pairings locked.
fn is_held(held: &watch::Receiver<()>) -> bool {
    held.has_changed().is_ok()
}

/// Runs `step` of the pairing of `held`; `None` when the pairing was cancelled first.
async fn until_cancelled<F: Future>(held: &watch::Receiver<()>, step: F) -> Option<F::Output> {
    let mut held = held.clone();
    tokio::select! {
        biased;
        // Nothing is ever sent: this ends with the pairing's entry.
        _ = held.changed() => None,
        out = step => Some(out),
    }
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
            connections: Mutex::default(),
            seen: Mutex::default(),
            replays: Mutex::default(),
            pairings: Mutex::default(),
            loops: Mutex::default(),
            calls: Mutex::default(),
            timing,
            changed: Box::new(changed),
            data: Box::new(data),
            watch: Mutex::default(),
            foreground: AtomicBool::new(true),
            alert: OnceLock::new(),
        })
    }

    /// Sets what shows a notification of an agent that turned `blocked` or `done`; once.
    pub fn on_alert(&self, alert: impl Fn(Alert) + Send + Sync + 'static) {
        let _ = self.alert.set(Box::new(alert));
    }

    /// Notes whether the app is shown; it starts shown. Only a hidden app notifies (owner
    /// decision 2026-12-19); what changes while it is shown is not notified later.
    pub fn set_foreground(&self, shown: bool) {
        self.foreground.store(shown, Ordering::Relaxed);
    }

    /// Notes `data` of `machine_id` and shows the notifications it makes due while the app is
    /// hidden.
    fn watch(&self, machine_id: &str, machine_name: &str, data: &Data) {
        let alerts = lock(&self.watch).observe(machine_id, machine_name, data);
        if self.foreground.load(Ordering::Relaxed) {
            return;
        }
        if let Some(show) = self.alert.get() {
            alerts.into_iter().for_each(show);
        }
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
                statuses.insert(machine.machine_id.clone(), Reported::now(status.clone()));
            }
        }
        drop((statuses, loops));
        (self.changed)();
    }

    /// The paired machines with the state of their connection.
    pub fn machines(&self) -> Vec<MachineView> {
        let statuses = lock(&self.statuses);
        let connections = lock(&self.connections);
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
                    .map_or(Status::Connecting, |r| r.status.clone()),
                retry_at: statuses.get(&m.machine_id).and_then(Reported::retry_at),
                connection: connections.get(&m.machine_id).copied().unwrap_or(0),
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
    /// compare with the one the machine shows. [`App::pair_cancel`] ends it with an error.
    pub async fn pair_start(&self, uri: &str, device_name: &str) -> Result<PairStarted, String> {
        let offer = PairingOffer::parse(uri).map_err(|e| e.to_string())?;
        let (alive, held) = watch::channel(());
        // An earlier pairing of the same offer ends here: its entry is dropped.
        lock(&self.pairings).insert(offer.offer_id.clone(), Pairing { offer: None, alive });
        let handshake = async {
            let key = self.keys(|keys| keys.device_key()).await?;
            pair(&offer, &key, device_name, now_ms())
                .await
                .map_err(|e| e.to_string())
        };
        let code = match until_cancelled(&held, handshake).await {
            Some(Ok(code)) => code,
            Some(Err(error)) => {
                self.end_pairing(&offer.offer_id, &held);
                return Err(error);
            }
            None => return Err(CANCELLED.into()),
        };
        let started = PairStarted {
            offer_id: offer.offer_id.clone(),
            machine_id: offer.machine_id.clone(),
            check_code: code.to_string(),
            expires_at: offer.expires_at,
        };
        let mut pairings = lock(&self.pairings);
        match pairings.get_mut(&started.offer_id) {
            Some(pairing) if is_held(&held) => pairing.offer = Some(offer),
            _ => return Err(CANCELLED.into()),
        }
        Ok(started)
    }

    /// Waits until the user confirmed the pairing of `offer_id` on the machine, then keeps the
    /// machine and connects to it; refused when the offer ends first. After
    /// [`App::pair_cancel`] it fails and keeps nothing, also when the machine accepted meanwhile.
    pub async fn pair_wait(self: &Arc<Self>, offer_id: &str) -> Result<PairOutcome, String> {
        let (offer, held) = lock(&self.pairings)
            .get_mut(offer_id)
            .and_then(|p| Some((p.offer.take()?, p.alive.subscribe())))
            .ok_or_else(|| format!("no pairing {offer_id} is under way"))?;
        let machine = PairedMachine::from_offer(&offer);
        let accepted = async {
            let key = self.keys(|keys| keys.device_key()).await?;
            let link = await_confirmation(&machine, &key, offer.expires_at, now_ms).await;
            Ok::<_, String>(link.is_ok().then_some(key))
        };
        let answer = until_cancelled(&held, accepted).await;
        // From here on a cancel finds no pairing: the machine is kept or was never.
        if !self.end_pairing(offer_id, &held) {
            return Err(CANCELLED.into());
        }
        let Some(key) = answer.ok_or(CANCELLED)?? else {
            return Ok(PairOutcome::Refused);
        };
        lock(&self.book)
            .add(machine.clone())
            .map_err(|e| format!("the machine could not be saved: {e}"))?;
        self.connect(machine, key);
        Ok(PairOutcome::Confirmed)
    }

    /// Ends the pairing with the offer of `uri` on this phone, in its handshake or its wait; its
    /// step fails and no machine is kept. Nothing is sent to the machine: a request it shows
    /// already stays there without access until the user refuses it or the offer ends. Nothing
    /// happens when no such pairing is under way, as after its confirmation was taken.
    pub fn pair_cancel(&self, uri: &str) {
        if let Ok(offer) = PairingOffer::parse(uri) {
            lock(&self.pairings).remove(&offer.offer_id);
        }
    }

    /// Takes the pairing of `offer_id` that `held` belongs to out of the ones under way; `false`
    /// when it was cancelled or replaced before.
    fn end_pairing(&self, offer_id: &str, held: &watch::Receiver<()>) -> bool {
        let mut pairings = lock(&self.pairings);
        is_held(held) && pairings.remove(offer_id).is_some()
    }

    /// Forgets the machine of `machine_id` on this phone: deletes it from the book, then ends its
    /// connection and drops what the phone knew of it. Nothing is sent to the machine, which keeps
    /// listing the phone, and the device key stays: it is the one of every pairing. When the book
    /// cannot be written nothing changes. A machine that is not paired is no error.
    pub fn remove(&self, machine_id: &str) -> Result<(), String> {
        let mut loops = lock(&self.loops);
        lock(&self.book)
            .remove(machine_id)
            .map_err(|e| format!("the machine could not be removed: {e}"))?;
        if let Some(running) = loops.remove(machine_id) {
            running.end();
        }
        lock(&self.calls).remove(machine_id);
        lock(&self.statuses).remove(machine_id);
        lock(&self.connections).remove(machine_id);
        lock(&self.seen).remove(machine_id);
        lock(&self.replays).remove(machine_id);
        lock(&self.watch).forget(machine_id);
        drop(loops);
        (self.changed)();
        Ok(())
    }

    /// Types `text` as a prompt to the agent of `terminal_id` (`agent.prompt`); the server's
    /// result, or its refusal verbatim.
    pub async fn agent_prompt(&self, machine_id: &str, terminal_id: &str, text: &str) -> CallReply {
        let params = json!({ "terminal_id": terminal_id, "text": text });
        self.call(machine_id, "agent.prompt", params).await
    }

    /// Answers the open question `question_id` of the agent of `terminal_id` with `choice`
    /// (`agent.answer`); the server's result, or its refusal verbatim.
    pub async fn agent_answer(
        &self,
        machine_id: &str,
        terminal_id: &str,
        question_id: &str,
        choice: &str,
    ) -> CallReply {
        let params = json!({
            "terminal_id": terminal_id,
            "question_id": question_id,
            "choice": choice,
        });
        self.call(machine_id, "agent.answer", params).await
    }

    /// Sends `method` over the open connection of `machine_id` and waits for its answer.
    async fn call(&self, machine_id: &str, method: &'static str, params: Value) -> CallReply {
        if !CALLS.contains(&method) {
            return Err(CallError::new(
                "not_allowed",
                &format!("the phone does not send {method}"),
            ));
        }
        let sender = lock(&self.calls).get(machine_id).cloned();
        let Some(sender) = sender else {
            return Err(CallError::new("not_found", "no such machine is paired"));
        };
        let (reply, answer) = oneshot::channel();
        let call = Call {
            method,
            params,
            reply,
        };
        if sender.send(call).is_err() {
            return Err(CallError::new(
                "not_connected",
                "the machine is not connected",
            ));
        }
        match tokio::time::timeout(STEP_TIMEOUT, answer).await {
            Ok(Ok(reply)) => reply,
            // Dropped in flight: the connection ended before the answer came.
            Ok(Err(_)) => Err(CallError::new(
                "connection_ended",
                "the connection ended before the machine answered",
            )),
            // The request may have reached the machine: its late answer is thrown away.
            Err(_) => Err(CallError::new(
                "timeout",
                "the machine did not answer in time; the request may have reached it",
            )),
        }
    }

    /// Runs the connection loop of `machine`, replacing one that runs already; nothing for a
    /// machine that was removed meanwhile.
    fn connect(self: &Arc<Self>, machine: PairedMachine, key: StaticKey) {
        let mut loops = lock(&self.loops);
        if lock(&self.book).get(&machine.machine_id).is_none() {
            return;
        }
        // The old loop's reports end before the new one starts.
        if let Some(old) = loops.remove(&machine.machine_id) {
            old.end();
        }
        let id = machine.machine_id.clone();
        let live = Arc::new(Mutex::new(true));
        let report = self.reporter(&machine, live.clone());
        let (calls, calls_rx) = mpsc::unbounded_channel();
        lock(&self.calls).insert(id.clone(), calls);
        let dial = RelayDial { machine, key };
        let task = tokio::spawn(supervise(dial, self.timing, calls_rx, report));
        loops.insert(id, Loop { task, live });
    }

    /// Takes the reports of the loop of `machine` for as long as `live` is set.
    fn reporter(
        self: &Arc<Self>,
        machine: &PairedMachine,
        live: Arc<Mutex<bool>>,
    ) -> impl FnMut(Report) + Send + use<> {
        let reported = machine.machine_id.clone();
        let name = machine.name.clone();
        let app = Arc::downgrade(self);
        let mut written = 0u64;
        move |report| {
            let live = lock(&live);
            if !*live {
                return;
            }
            let Some(app) = app.upgrade() else { return };
            match report {
                Report::Status(status) => {
                    if matches!(status, Status::Connected { .. }) {
                        *lock(&app.connections).entry(reported.clone()).or_default() += 1;
                    }
                    lock(&app.statuses).insert(reported.clone(), Reported::now(status));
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
                    app.watch(&reported, &name, &data);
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
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        // Only aborted: the last `Arc` may be dropped inside a report, which holds `live`.
        for (_, running) in lock(&self.loops).drain() {
            running.task.abort();
        }
    }
}

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;
