//! Writing `server.json`: at once, or later for a change that comes in bursts (a resize).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::agent_state::REPORT_PERSIST_EVERY;
use crate::{Inner, Shared, lock, now_millis, store};

/// The write that [`Shared::persist_later`] has scheduled.
pub(crate) struct Later {
    pending: AtomicBool,
    /// [`REPORT_PERSIST_EVERY`] in milliseconds; tests shorten it.
    pub(crate) delay_ms: AtomicU64,
    /// Every write waits for it, so a test can make one block.
    #[cfg(test)]
    pub(crate) gate: std::sync::Mutex<()>,
}

impl Default for Later {
    fn default() -> Self {
        Self {
            pending: AtomicBool::new(false),
            delay_ms: AtomicU64::new(REPORT_PERSIST_EVERY.as_millis() as u64),
            #[cfg(test)]
            gate: std::sync::Mutex::default(),
        }
    }
}

impl Shared {
    /// Writes `server.json` (spaces, tabs, id counter, running terminals, grants) on every change
    /// of them (each host's `seq` goes along, not a change of its own); `false`: not written.
    pub(crate) fn persist(&self, inner: &Inner) -> bool {
        #[cfg(test)]
        let _gate = lock(&self.later.gate);
        if self.stopped.load(Ordering::SeqCst) {
            return false;
        }
        let next_id = self.next_id.load(Ordering::Relaxed);
        let (now, now_ms) = (Instant::now(), now_millis());
        let terminals = inner
            .terminals
            .iter()
            .filter_map(|t| t.stored(now, now_ms))
            .collect();
        let (file, schedules, grants) = (&self.state_file, inner.schedules.stored(), self.grants());
        let saved = store::save(file, &inner.layout, next_id, terminals, schedules, &grants);
        if let Err(e) = &saved {
            self.log("store", &format!("could not save {}: {e}", file.display()));
        }
        saved.is_ok()
    }

    /// Writes `server.json` once, [`REPORT_PERSIST_EVERY`] after the first call that has no write
    /// waiting: for a change whose loss costs nothing, as the sync must not be paid under `inner`
    /// at every step. Called with `inner` held, so the write sees every change before it.
    pub(crate) fn persist_later(&self) {
        if self.later.pending.swap(true, Ordering::SeqCst) {
            return;
        }
        let Some(me) = self.me.get().cloned() else {
            return;
        };
        let delay = Duration::from_millis(self.later.delay_ms.load(Ordering::Relaxed));
        thread::spawn(move || {
            // A park may wake early; the write then only comes sooner.
            thread::park_timeout(delay);
            let Some(shared) = me.upgrade() else {
                return;
            };
            let inner = lock(&shared.inner);
            shared.later.pending.store(false, Ordering::SeqCst);
            shared.persist(&inner);
        });
    }
}
