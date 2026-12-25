//! The event subscriptions and their bounded queues. A client that stops reading (a suspended
//! app, a stuck SSH connection) is removed once more than a fixed number of events wait for it,
//! and its connection is closed. The bound is a length and not a write timeout, so it also holds
//! on Windows named pipes, which have none.

use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::sync::mpsc::{self, Receiver, Sender};

use super::*;

/// How many events may wait for a subscriber; far above the burst of a large layout apply.
pub(crate) const SUBSCRIBER_QUEUE: usize = 4096;

static NEXT_SUBSCRIBER: AtomicU64 = AtomicU64::new(1);

/// The receiver of a queue is gone.
pub(crate) struct Gone;

/// The sending side of a subscription's queue.
pub(crate) struct EventTx {
    tx: Sender<Event>,
    queued: Arc<AtomicUsize>,
    full: Arc<AtomicBool>,
    bound: usize,
    on_full: Box<dyn Fn() + Send>,
}

/// The receiving side of a subscription's queue.
pub(crate) struct EventRx {
    rx: Receiver<Event>,
    queued: Arc<AtomicUsize>,
    full: Arc<AtomicBool>,
}

/// A queue of at most `bound` events; `on_full` runs once, for the first event beyond it.
pub(crate) fn queue(bound: usize, on_full: Box<dyn Fn() + Send>) -> (EventTx, EventRx) {
    let (tx, rx) = mpsc::channel();
    let queued = Arc::new(AtomicUsize::new(0));
    let full = Arc::new(AtomicBool::new(false));
    let sender = EventTx {
        tx,
        queued: Arc::clone(&queued),
        full: Arc::clone(&full),
        bound,
        on_full,
    };
    (sender, EventRx { rx, queued, full })
}

impl EventTx {
    /// Queues the event without ever blocking; `Err` when the receiver is gone. A full queue
    /// drops it and every later one: the subscription is being removed.
    pub(crate) fn send(&self, event: Event) -> Result<(), Gone> {
        if self.is_full() {
            return Ok(());
        }
        if self.queued.load(Ordering::SeqCst) >= self.bound {
            self.full.store(true, Ordering::SeqCst);
            (self.on_full)();
            return Ok(());
        }
        self.queued.fetch_add(1, Ordering::SeqCst);
        self.tx.send(event).map_err(|_| Gone)
    }

    pub(crate) fn is_full(&self) -> bool {
        self.full.load(Ordering::SeqCst)
    }
}

impl EventRx {
    pub(crate) fn is_full(&self) -> bool {
        self.full.load(Ordering::SeqCst)
    }

    fn took(&self, event: Event) -> Option<Event> {
        self.queued.fetch_sub(1, Ordering::SeqCst);
        (!self.is_full()).then_some(event)
    }

    /// The events as they come; ends when the subscription is removed. What still waits in a
    /// full queue is not delivered.
    pub(crate) fn iter(&self) -> impl Iterator<Item = Event> + '_ {
        std::iter::from_fn(|| self.rx.recv().ok().and_then(|e| self.took(e)))
    }

    /// The events that wait now.
    #[cfg(test)]
    fn try_iter(&self) -> impl Iterator<Item = Event> + '_ {
        std::iter::from_fn(|| self.rx.try_recv().ok().and_then(|e| self.took(e)))
    }
}

/// An open event subscription and what its client said it is.
pub(crate) struct Subscriber {
    pub(crate) id: u64,
    pub(crate) kind: ClientKind,
    /// The client said what it is. Only these get `server.clients_changed`: an older client
    /// cannot parse the event and would resync in a loop.
    pub(crate) declared: bool,
    /// It asked for `run_events` ([`Event::RunEvents`], #692).
    pub(crate) runs: bool,
    /// It shows the confirmations of agents' writes (#615).
    pub(crate) confirms: bool,
    pub(crate) tx: EventTx,
}

/// What a new subscription reads: first what it is told at once (the replay of the followed
/// runs, the awake state), which does not count against the bound, then the queue.
pub(crate) struct Subscription {
    pub(crate) id: u64,
    pub(crate) replay: Vec<Event>,
    pub(crate) events: EventRx,
}

/// Sends the event to the subscribers that declared a client, dropping the ones that went away.
pub(crate) fn notify_declared(subs: &mut Vec<Subscriber>, event: &Event) {
    subs.retain(|s| !s.declared || s.tx.send(event.clone()).is_ok());
}

impl Shared {
    /// The kinds of the subscribed clients, sorted.
    pub(crate) fn client_kinds(&self) -> Vec<ClientKind> {
        let mut kinds: Vec<_> = lock(&self.subscribers).iter().map(|s| s.kind).collect();
        kinds.sort();
        kinds
    }

    /// What runs when a subscriber falls behind: on a thread of its own, since the sender holds
    /// the `subscribers` lock. `conn` is closed, which wakes a writer blocked on it (not on a
    /// named pipe).
    fn drop_slow(&self, id: u64, kind: ClientKind, conn: Option<Conn>) -> Box<dyn Fn() + Send> {
        let me = self.me.get().cloned().unwrap_or_default();
        let bound = self.subscriber_queue.load(Ordering::Relaxed);
        Box::new(move || {
            let (me, conn) = (me.clone(), conn.clone());
            thread::spawn(move || {
                let Some(shared) = me.upgrade() else { return };
                if let Some(conn) = conn {
                    // Ended already, or nothing to shut down.
                    let _ = conn.shutdown();
                }
                shared.remove_subscriber(id);
                let kind = format!("{kind:?}").to_lowercase();
                shared.log(
                    "server",
                    &format!(
                        "removed the subscriber {id} ({kind}): more than {bound} events waited"
                    ),
                );
            });
        })
    }

    /// Registers a subscription and tells the others; the new one learns from `ping`. One that
    /// asks for `runs` first gets the events of the followed runs from the start.
    pub(crate) fn add_subscriber(
        &self,
        kind: ClientKind,
        declared: bool,
        runs: bool,
        confirms: bool,
        conn: Option<Conn>,
    ) -> Subscription {
        let id = NEXT_SUBSCRIBER.fetch_add(1, Ordering::Relaxed);
        let bound = self.subscriber_queue.load(Ordering::Relaxed);
        let (tx, events) = queue(bound, self.drop_slow(id, kind, conn));
        // Held until the subscription is listed, so no run event falls between the two.
        let followed = runs.then(|| lock(&self.runs));
        let mut replay = followed.as_ref().map_or_else(Vec::new, |f| f.replay());
        let mut subs = lock(&self.subscribers);
        replay.extend(self.awake_announcement(declared));
        let event = Event::ServerClientsChanged {
            clients: {
                let mut k: Vec<_> = subs.iter().map(|s| s.kind).collect();
                k.push(kind);
                k.sort();
                k
            },
        };
        notify_declared(&mut subs, &event);
        subs.push(Subscriber {
            id,
            kind,
            declared,
            runs,
            confirms,
            tx,
        });
        Subscription { id, replay, events }
    }

    /// Drops a subscription (ending its event loop) and tells the rest.
    pub(crate) fn remove_subscriber(&self, id: u64) {
        let mut subs = lock(&self.subscribers);
        let before = subs.len();
        subs.retain(|s| s.id != id);
        if subs.len() == before {
            return;
        }
        let mut clients: Vec<_> = subs.iter().map(|s| s.kind).collect();
        clients.sort();
        let event = Event::ServerClientsChanged { clients };
        notify_declared(&mut subs, &event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_queue_takes_its_bound_and_reports_the_first_event_beyond_it_once() {
        let calls = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&calls);
        let (tx, rx) = queue(
            2,
            Box::new(move || {
                counted.fetch_add(1, Ordering::SeqCst);
            }),
        );
        let event = Event::LimitsChanged {};
        assert!(tx.send(event.clone()).is_ok());
        assert!(tx.send(event.clone()).is_ok());
        // Reading makes room: two wait again after this.
        assert_eq!(rx.try_iter().next(), Some(Event::LimitsChanged {}));
        assert!(tx.send(event.clone()).is_ok());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert!(tx.send(event.clone()).is_ok());
        assert!(tx.send(event).is_ok());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(rx.try_iter().next(), None);
    }
}
