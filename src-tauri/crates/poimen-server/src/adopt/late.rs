//! A host whose `hello` did not come within the adoption's timeout is late, not gone (#2646): its
//! terminal is listed as running, without a host, while a thread of its own tries again. No try
//! runs under the server's `inner` lock.

use std::sync::mpsc::{self, Receiver, Sender};

use super::*;

/// The times of the adoption.
#[derive(Debug, Clone, Copy)]
pub struct AdoptTimes {
    /// How long one try waits for the host's `hello`.
    pub hello: Duration,
    /// The pause between two tries.
    pub pause: Duration,
    /// How long after the start of the adoption a late host is still tried again.
    pub late_for: Duration,
}

impl Default for AdoptTimes {
    fn default() -> Self {
        Self {
            hello: host::ADOPT_TIMEOUT,
            pause: Duration::from_secs(1),
            late_for: Duration::from_secs(60),
        }
    }
}

/// Where the host of a terminal without a connection listens.
pub(crate) struct Hostless {
    pub endpoint: PathBuf,
    /// The last `seq` read from the host; 0 once the terminal is only its history.
    pub seq: u64,
    /// Set while the host is tried again; `None`: the terminal is only its history (#1195).
    pub late: Option<Arc<Late>>,
}

impl Hostless {
    pub fn ended(endpoint: PathBuf) -> Self {
        Self {
            endpoint,
            seq: 0,
            late: None,
        }
    }
}

/// What the tries of one late host share with the rest of the server.
pub(crate) struct Late {
    /// The terminal is closed: the host is ended when it answers.
    closed: AtomicBool,
    /// The host `seq` the shown grid covers; `None`: the log gave no grid.
    shown: Option<u64>,
    /// Disconnects when the tries are over.
    over: Mutex<Receiver<()>>,
}

impl Late {
    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// Waits until the tries are over.
    pub fn wait(&self) {
        let _ = lock(&self.over).recv();
    }
}

impl TerminalEntry {
    /// Whether the host has not answered yet and is still tried.
    pub(crate) fn is_late(&self) -> bool {
        self.hostless.as_ref().is_some_and(|h| h.late.is_some())
    }
}

/// One late host, as its thread knows it.
struct Retry {
    id: String,
    endpoint: PathBuf,
    seq: u64,
    times: AdoptTimes,
    started: Instant,
    late: Arc<Late>,
}

/// Lists the terminal of a late host (with the screen of its history log) and starts the tries.
/// The host of a terminal whose space is gone is only tried to be ended.
pub(super) fn retry(
    shared: &Arc<Shared>,
    inner: &mut Inner,
    t: store::StoredTerminal,
    rebuilt: Option<rebuild::Rebuilt>,
    times: AdoptTimes,
    started: Instant,
) {
    let (over, receiver) = mpsc::channel();
    let listed = inner.layout.space(&t.space_id).is_ok();
    let (cols, rows) = (t.cols.max(1), t.rows.max(1));
    let stream = listed.then(|| new_stream(shared, &t.id, cols, rows));
    let shown = stream.as_ref().and_then(|stream| {
        let rebuilt = rebuilt?;
        stream.restore(rebuilt.emulator, rebuilt.seq);
        Some(rebuilt.seq)
    });
    let retry = Retry {
        id: t.id.clone(),
        endpoint: t.endpoint.clone(),
        seq: t.seq,
        times,
        started,
        late: Arc::new(Late {
            closed: AtomicBool::new(!listed),
            shown,
            over: Mutex::new(receiver),
        }),
    };
    shared.log(
        "server",
        &format!(
            "terminal {} ({}): its host has not answered yet; it is tried again",
            t.id,
            t.endpoint.display()
        ),
    );
    inner.late.push(Arc::clone(&retry.late));
    match stream {
        Some(stream) => {
            let hostless = Hostless {
                endpoint: t.endpoint.clone(),
                seq: t.seq,
                late: Some(Arc::clone(&retry.late)),
            };
            let mut entry = running(t, stream);
            entry.hostless = Some(hostless);
            inner.terminals.push(entry);
        }
        None => {
            log_dropped(shared, &t, &format!("its space {} is gone", t.space_id));
            held::discard(t.held.as_ref());
        }
    }
    let shared = Arc::clone(shared);
    thread::spawn(move || retry.run(&shared, over));
}

impl Retry {
    /// Tries until the host answers, is found gone or the time is up. `_over` drops at the end.
    fn run(self, shared: &Arc<Shared>, _over: Sender<()>) {
        // The try of the adoption itself counts.
        let mut tries = 1;
        let why = loop {
            // The server let its hosts go to the next one.
            if shared.stopped.load(Ordering::SeqCst) && !self.late.is_closed() {
                return;
            }
            if self.started.elapsed() >= self.times.late_for {
                break "no hello".to_owned();
            }
            thread::sleep(self.times.pause);
            tries += 1;
            match host::reach(&self.endpoint, self.seq, self.times.hello) {
                Ok(reached) => return self.answered(shared, reached, tries),
                Err(e) if e.kind() == io::ErrorKind::TimedOut => {}
                Err(e) => break e.to_string(),
            }
        };
        self.give_up(shared, tries, &why);
    }

    /// Where the terminal is while it waits for this host.
    fn index(&self, inner: &Inner) -> Option<usize> {
        inner.terminals.iter().position(|t| {
            let late = t.hostless.as_ref().and_then(|h| h.late.as_ref());
            late.is_some_and(|l| Arc::ptr_eq(l, &self.late))
        })
    }

    /// The late host answered: the terminal goes on as an adopted one.
    fn answered(&self, shared: &Arc<Shared>, reached: host::Reached, tries: u32) {
        let mut inner = lock(&shared.inner);
        let Some(index) = self.index(&inner) else {
            drop(inner);
            // Closed meanwhile, not let go to the next server.
            if self.late.is_closed() {
                reached.end();
            }
            return;
        };
        let entry = &mut inner.terminals[index];
        let read_from = match self.late.shown {
            Some(seq) if seq <= reached.seq => seq,
            shown => {
                // A log of records the host never had: its grid goes.
                if shown.is_some() {
                    entry.stream.clear();
                }
                entry.stream.start_log();
                0
            }
        };
        let (cols, rows) = (reached.size.cols.max(1), reached.size.rows.max(1));
        if (cols, rows) != (entry.info.cols, entry.info.rows) {
            (entry.info.cols, entry.info.rows) = (cols, rows);
            entry.stream.resized(cols, rows);
        }
        shared.log(
            "server",
            &format!(
                "adopted terminal {} ({}), host version {}, after {tries} tries",
                self.id,
                self.endpoint.display(),
                reached.version()
            ),
        );
        follow(shared, entry, reached, read_from);
        // Not before: the wait for the marker ends at a terminal without a host.
        if entry.held.is_some() {
            held::wait(shared, &self.id);
        }
        let stream = Arc::clone(&entry.stream);
        shared.persist(&inner);
        drop(inner);
        // A controller that attached meanwhile gets what an attach sets going.
        if stream.has_controller() {
            shared.controller_attached(&stream, &self.id);
        }
    }

    /// The last try failed: the terminal ends as one whose host is gone at the adoption.
    fn give_up(&self, shared: &Arc<Shared>, tries: u32, why: &str) {
        let told = format!(
            "terminal {} ({}): its host did not answer ({why}) after {tries} tries in {} ms",
            self.id,
            self.endpoint.display(),
            self.started.elapsed().as_millis()
        );
        let mut inner = lock(&shared.inner);
        let Some(index) = self.index(&inner) else {
            drop(inner);
            if self.late.is_closed() {
                shared.log("server", &told);
                host::send_kill(&self.endpoint, self.seq);
            }
            return;
        };
        let stored = inner.terminals[index].stored(Instant::now(), now_millis());
        let now = shared.clock_ms();
        let ended = stored.and_then(|t| {
            let rebuilt = read_log(shared, &t.id, (t.cols, t.rows));
            ended(shared, &t, rebuilt)
        });
        if let Some(ended) = ended {
            shared.log(
                "server",
                &format!("{told}; kept as an ended terminal with its history"),
            );
            let old = std::mem::replace(&mut inner.terminals[index], ended);
            shared.close_access(old.access.as_ref());
            held::discard(old.held.as_ref());
            crate::scripts::terminal_ended(shared, &self.id, now);
            old.stream.exited(None);
            shared.verify_ended(&mut inner, &self.id, None);
            inner.schedules.ended(&self.id, None, now);
            shared.publish(Event::TerminalExited {
                terminal_id: self.id.clone(),
                exit_code: None,
            });
        } else {
            shared.log("server", &format!("{told}; removed"));
            shared.verify_ended(&mut inner, &self.id, None);
            let entry = inner.terminals.remove(index);
            inner.schedules.ended(&self.id, None, now);
            crate::close_entry(shared, entry);
            let events = inner.layout.remove_terminal(&self.id);
            crate::publish_all(shared, events);
        }
        shared.persist(&inner);
    }
}
