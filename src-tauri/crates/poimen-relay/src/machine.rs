//! The registered machines and the messages a device's connection sends to its machine's.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::{Notify, mpsc, oneshot};
use tokio_tungstenite::tungstenite::Bytes;

use crate::wire::StreamId;

/// Frames waiting for one device before the relay drops it as too slow.
pub(crate) const DEVICE_QUEUE: usize = 64;
/// Messages waiting for one machine; a device waits when it is full.
pub(crate) const MACHINE_QUEUE: usize = 256;

pub(crate) enum ToMachine {
    /// A device wants a stream; the machine's connection answers with its id.
    Open {
        session: String,
        device: mpsc::Sender<Bytes>,
        reply: oneshot::Sender<StreamId>,
    },
    Frame {
        stream: StreamId,
        payload: Bytes,
    },
    /// The device's connection ended.
    Closed {
        stream: StreamId,
    },
}

struct Entry {
    generation: u64,
    tx: mpsc::Sender<ToMachine>,
    replaced: Arc<Notify>,
}

/// The machines connected now, by machine id. Nothing of it is written to disk.
#[derive(Default)]
pub(crate) struct Registry {
    inner: Mutex<(u64, HashMap<String, Entry>)>,
}

/// A registration as its own connection holds it.
pub(crate) struct Registration {
    pub generation: u64,
    /// Notified when a newer connection proved the same key and took the id over.
    pub replaced: Arc<Notify>,
    /// Whether an older connection held the id until now.
    pub took_over: bool,
}

impl Registry {
    /// Registers `id` for the connection that proved its key; an older one is told to close.
    pub fn register(&self, id: &str, tx: mpsc::Sender<ToMachine>) -> Registration {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.0 += 1;
        let generation = inner.0;
        let replaced = Arc::new(Notify::new());
        let entry = Entry {
            generation,
            tx,
            replaced: replaced.clone(),
        };
        let old = inner.1.insert(id.to_string(), entry);
        if let Some(old) = &old {
            old.replaced.notify_one();
        }
        Registration {
            generation,
            replaced,
            took_over: old.is_some(),
        }
    }

    /// Removes `id` if it still belongs to the connection of `generation`.
    pub fn unregister(&self, id: &str, generation: u64) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if inner.1.get(id).is_some_and(|e| e.generation == generation) {
            inner.1.remove(id);
        }
    }

    pub fn lookup(&self, id: &str) -> Option<mpsc::Sender<ToMachine>> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.1.get(id).map(|e| e.tx.clone())
    }
}
