//! The bookkeeping of the follows that are started by async commands.

use std::collections::HashMap;
use std::sync::Mutex;

/// The running subagent transcript watches by key: one per frontend follower (the output panel,
/// each visible flow tab), each with at most one watch.
#[derive(Default)]
pub(crate) struct SubagentWatch(pub(crate) Mutex<Watches<FollowHandle>>);
/// The usage-only follows of `tokens_watch` (#895), one per agent terminal.
#[derive(Default)]
pub(crate) struct TokenWatch(pub(crate) Mutex<Watches<FollowHandle>>);

/// A running transcript follow of either kind (a local file watch, or the poll of a machine's
/// server); dropping it stops it.
pub(crate) type FollowHandle = Box<dyn std::any::Any + Send>;

/// Values by key, each with the generation of the latest command for that key.
///
/// Every command takes a generation when it starts; a result that finishes after a newer command
/// for the same key (another watch or an unwatch) began is stale and dropped instead of stored.
/// Generations are unique across keys, so a key removed and begun again never matches an older
/// in-flight command.
pub(crate) struct Watches<T> {
    pub(crate) next: u64,
    pub(crate) slots: HashMap<String, (u64, Option<T>)>,
}

impl<T> Default for Watches<T> {
    fn default() -> Self {
        Self {
            next: 0,
            slots: HashMap::new(),
        }
    }
}

impl<T> Watches<T> {
    /// A new command for `key` starts: older in-flight commands for it become stale.
    pub(crate) fn begin(&mut self, key: &str) -> u64 {
        self.next += 1;
        self.slots.entry(key.to_owned()).or_insert((0, None)).0 = self.next;
        self.next
    }

    /// Stores `value` for `key` unless a newer command began since `generation` or the key was
    /// removed; the previous value is dropped (stopped) when stored. `false` for a stale result,
    /// which is dropped.
    pub(crate) fn store(&mut self, key: &str, generation: u64, value: Option<T>) -> bool {
        match self.slots.get_mut(key) {
            Some(slot) if slot.0 == generation => {
                slot.1 = value;
                true
            }
            _ => false,
        }
    }

    /// Drops the value of `key` and makes every in-flight command for it stale.
    pub(crate) fn remove(&mut self, key: &str) {
        self.slots.remove(key);
    }
}
