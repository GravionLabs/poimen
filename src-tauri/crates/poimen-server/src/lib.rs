//! `poimen-server`: a headless daemon that runs the terminals, so shells and agents keep running
//! when the app closes. Each terminal's PTY and child live in a `poimen-pty-host` of its own,
//! which the server reads as a client (`host.rs`, ADR 0009). One server per user listens on a
//! local socket (Unix socket, named pipe on Windows; `docs/protocol.md`). It keeps spaces (name,
//! cwd) with terminals, and per space the tabs in order with a split tree each (`tabs.rs`).
//! Spaces, tabs and the running terminals persist in `server.json` (`store.rs`); a new server
//! adopts the hosts of that list (#604) and drops the leaves whose terminal did not come back.
mod adopt;
mod agent_answer;
mod agent_prompt;
mod agent_state;
mod awake;
pub mod check;
pub mod claude;
pub mod claude_hold;
pub mod codex;
// The tests include `test-support/server_dir.rs`, which names this crate.
extern crate self as poimen_server;
mod config;
mod confirm;
mod connection;
use connection::{Attachment, ConnectionContext};
pub mod copilot;
mod create;
mod device_allow;
mod devices;
mod emulator;
mod file_write;
mod finished;
pub mod gemini;
mod hex_color;
mod hibernate;
pub mod history;
pub mod hook;
mod host;
mod input;
pub mod integration;
pub mod limits;
mod lock_file;
pub mod log;
mod lookups;
pub mod mcp_config;
mod memory;
mod notify;
pub mod opencode;
mod outbox;
mod persist;
mod ports;
mod processes;
mod pty;
mod records;
mod relay_client;
mod replace;
pub mod report;
mod reports;
mod resources;
mod revive;
mod runs;
pub mod safe_outputs;
pub mod sandbox;
mod scheduler;
mod scripts;
mod settings_reread;
mod shutdown;
mod space_build;
mod space_ops;
mod tab_split;
mod test_dir;
use space_ops::{space_apply_layout, space_create};
pub mod stdio;
mod store;
mod stream;
mod tab_ops;
mod terminal_start;
use terminal_start::{start_terminal, terminal_create};
mod tokens;
use records::records_event;
use tab_ops::{close_entry, publish_all};
use tokens::{terminal_clear_tokens, terminal_report_tokens, tokens_changed};
mod tabs;
mod transcript;
use transcript::{Followed, agent_transcript};
mod repo_requests;
mod typing;
mod worktree_requests;
use worktree_requests::{worktree_cleanup, worktree_create};

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::thread;
use std::time::{Duration, Instant};
use typing::type_commands;

pub use config::Config;
pub use devices::DeviceLink;
use emulator::Colors;
use poimen_core::agent_events::{self, RepoCache};
use poimen_core::repos;
use poimen_protocol::{
    self as proto, AgentInfo, AgentStatus, AttachMode, ClientKind, ErrorCode, Event,
    EventsSubscribe, PROTOCOL_VERSION, PingResult, Request, Response, SpaceList, Terminal,
    TerminalAttach, TerminalDetach, TerminalInput, TerminalReportAgent, TerminalResize,
    TerminalStatus,
};
use serde_json::{Value, json};

use agent_state::{REPORT_PERSIST_EVERY, agent_event, reset_error_on_input};
pub use emulator::DEFAULT_SCROLLBACK;
pub use host::{Launch, PtyHost, host_beside};
pub use lock_file::StartError;
pub use store::state_file_path;
use stream::{CLIENT_QUEUE, Line, Link, TermStream, line_of, write_stream};

/// How often the tokens with a TTL are checked.
const TOKEN_SWEEP: Duration = Duration::from_millis(500);

/// How often the user config is read again for `agents.silentAfter` (#898).
const SETTINGS_REREAD: Duration = Duration::from_secs(30);

const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

use poimen_client::transport::{self, Conn, Entry, Listener};

impl Config {
    /// The paths of this user (`POIMEN_SOCKET`, `POIMEN_STATE_DIR` override the defaults) and
    /// the scrollback (`POIMEN_SCROLLBACK`, lines, default [`DEFAULT_SCROLLBACK`]).
    pub fn from_env() -> Self {
        Self {
            socket: proto::socket_path(),
            state_file: state_file_path(),
            history_dir: state_file_path().with_file_name("history"),
            scrollback: std::env::var("POIMEN_SCROLLBACK")
                .ok()
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(DEFAULT_SCROLLBACK),
            home: std::env::home_dir().filter(|h| !h.as_os_str().is_empty()),
            pty_host: PtyHost::beside_server(),
        }
    }
}

use lookups::{invalid, now_millis, tab_json, terminal_mut};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

struct TerminalEntry {
    info: Terminal,
    /// The terminal's host (endpoint, last `seq` read, connection); `None` once it has exited.
    host: Option<host::Handle>,
    /// Set for a terminal that is only its history after its host was gone (#1195): the
    /// endpoint the host had, kept so the next server finds the log again.
    ended_endpoint: Option<PathBuf>,
    /// The screen state and the attached clients; outlives the process.
    stream: Arc<TermStream>,
    /// `seq` of the last accepted agent report; older or equal reports are dropped.
    agent_seq: Option<u64>,
    /// When the terminal list was last written for an agent report (#897), for the 10 s limit on
    /// reports that change nothing but `reported_at`.
    agent_persisted: Option<Instant>,
    /// The status the program itself reports with OSC 7501 (#681); while it is set it is the
    /// terminal's `agent` and hook reports do not change it.
    osc: Option<AgentInfo>,
    /// The status of the hooks while `osc` is set, back in `agent` when `osc` ends.
    hook_agent: Option<AgentInfo>,
    /// The child records of OSC 7501 reports with an `id` (#684); `info.records` is their view.
    records: records::Records,
    /// Who set which token and until when; `info.tokens` is the visible name-to-value view.
    tokens: Vec<TokenEntry>,
    /// The process runs in a sandbox ([`store::StoredTerminal::sandboxed`]).
    sandboxed: bool,
    /// A resume of the hibernated agent is under way (#904); not persisted, never two at once.
    resuming: bool,
    /// When input last reached the terminal through `terminal.input` (#988), in ms; in memory,
    /// not persisted. Hibernation skips an agent that got input after its `done`.
    last_input_ms: Option<u64>,
    /// When input a person or an agent typed last reached it ([`finished::is_typed`]).
    last_typed_ms: Option<u64>,
    /// When the blocked agent last reported a dialog (#1989), kept also when no question is open.
    question_reported_ms: Option<u64>,
    /// The latest agent session of this terminal (#1232), kept after `/clear` and `gone`.
    last_agent: Option<store::LastAgent>,
}

struct TokenEntry {
    name: String,
    source: String,
    expires: Option<Instant>,
}

impl TerminalEntry {
    /// The entry as the terminal list keeps it; `None` once the terminal has exited (no host).
    fn stored(&self, now: Instant, now_ms: u64) -> Option<store::StoredTerminal> {
        // A terminal that is only its history is listed again, so a second restart keeps it.
        let (endpoint, seq) = match (&self.host, &self.ended_endpoint) {
            (Some(host), _) if self.info.status != TerminalStatus::Exited => {
                (host.endpoint().to_path_buf(), host.seq())
            }
            (None, Some(endpoint)) => (endpoint.clone(), 0),
            _ => return None,
        };
        let tokens = self
            .tokens
            .iter()
            .filter_map(|t| {
                Some(store::StoredToken {
                    name: t.name.clone(),
                    value: self.info.tokens.get(&t.name)?.clone(),
                    source: t.source.clone(),
                    expires_at_ms: t.expires.map(|at| {
                        let left = u64::try_from(at.saturating_duration_since(now).as_millis())
                            .unwrap_or(u64::MAX);
                        now_ms.saturating_add(left)
                    }),
                })
            })
            .collect();
        Some(store::StoredTerminal {
            id: self.info.id.clone(),
            space_id: self.info.space_id.clone(),
            name: self.info.name.clone(),
            cwd: self.info.cwd.clone(),
            program: self.info.program.clone(),
            from_command: self.info.from_command,
            args: self.info.args.clone(),
            cols: self.info.cols,
            rows: self.info.rows,
            endpoint,
            seq,
            agent: self.info.agent.clone(),
            osc: self.program_status(),
            hook_agent: self.hook_agent.clone(),
            agent_seq: self.agent_seq,
            records: self.records.raw().to_vec(),
            sandboxed: self.sandboxed,
            hibernated: self.info.hibernated.clone(),
            started_by: self.info.started_by.clone(),
            run: self.info.run.clone(),
            task: self.info.task.clone(),
            report: self.info.report.clone(),
            dispatch: self.info.dispatch.clone(),
            account: self.info.account.clone(),
            sandbox: self.info.sandbox.clone(),
            last_agent: self.last_agent.clone(),
            tokens,
        })
    }

    /// One signal of the output. Only the root OSC 7501 record counts; the program's status replaces the
    /// hook status until it clears it, at RIS, or when a new prompt drops `working` and `blocked`.
    fn apply_signal(&mut self, signal: emulator::Signal, now_ms: u64) {
        use emulator::{ReportState, Signal};
        match signal {
            Signal::Ris => {
                self.end_osc();
                self.records.clear();
            }
            Signal::Prompt => {
                self.records.end_active();
                if self.osc.as_ref().is_some_and(|a| {
                    matches!(a.status, AgentStatus::Working | AgentStatus::Blocked)
                }) {
                    self.end_osc();
                }
            }
            Signal::Report(report) => {
                if report.id.is_some() {
                    return self.records.apply(report, now_ms);
                }
                let status = match report.state {
                    Some(ReportState::Idle) => AgentStatus::Idle,
                    Some(ReportState::Working) => AgentStatus::Working,
                    Some(ReportState::Blocked) => AgentStatus::Blocked,
                    Some(ReportState::Done) => AgentStatus::Done,
                    Some(ReportState::Error) => AgentStatus::Error,
                    Some(ReportState::Clear) => {
                        self.records.clear();
                        return self.end_osc();
                    }
                    None => return,
                };
                let text = report
                    .msg
                    .as_deref()
                    .and_then(poimen_protocol::clean_message);
                let before = self.osc.clone();
                let (message, message_at) = match text {
                    Some(text)
                        if before.as_ref().and_then(|a| a.message.as_ref()) == Some(&text) =>
                    {
                        (Some(text), before.as_ref().and_then(|a| a.message_at))
                    }
                    Some(text) => (Some(text), Some(now_ms)),
                    None if status == AgentStatus::Working => (None, None),
                    None => before
                        .as_ref()
                        .map_or((None, None), |a| (a.message.clone(), a.message_at)),
                };
                if self.osc.is_none() {
                    self.hook_agent = self.info.agent.take();
                }
                let next = AgentInfo {
                    status,
                    agent: report.app,
                    message,
                    message_at,
                    progress: report.progress,
                    // The kind of a block only means something while blocked.
                    kind: report.kind.filter(|_| status == AgentStatus::Blocked),
                    tone: report.tone.filter(|_| status == AgentStatus::Done),
                    title: report
                        .title
                        .as_deref()
                        .and_then(poimen_protocol::clean_message),
                    reported_at: Some(now_ms),
                    status_since: match before.as_ref() {
                        Some(b) if b.status == status => b.status_since.or(Some(now_ms)),
                        _ => Some(now_ms),
                    },
                    seen_at: before.as_ref().and_then(|a| a.seen_at),
                    ..Default::default()
                };
                self.osc = Some(next.clone());
                self.info.agent = Some(next);
            }
        }
    }

    /// `info.records` follows the records (and the root's `app` they inherit); true when it changed.
    fn sync_records(&mut self) -> bool {
        let view = self.records.view(self.info.agent.as_ref());
        let changed = view != self.info.records;
        self.info.records = view;
        changed
    }

    /// The program's status ends: the status of the hooks applies again.
    fn end_osc(&mut self) {
        if self.osc.take().is_some() {
            self.info.agent = self.hook_agent.take();
        }
    }

    /// Drops the tokens whose time is up; true when any went.
    fn expire_tokens(&mut self, now: Instant) -> bool {
        let before = self.tokens.len();
        let info = &mut self.info;
        self.tokens.retain(|t| {
            let alive = t.expires.is_none_or(|at| at > now);
            if !alive {
                info.tokens.remove(&t.name);
            }
            alive
        });
        self.tokens.len() != before
    }
}

#[derive(Default)]
struct Inner {
    /// The spaces with their tabs and split trees.
    layout: tabs::Layout,
    terminals: Vec<TerminalEntry>,
    schedules: scheduler::State,
}

static NEXT_SUBSCRIBER: AtomicU64 = AtomicU64::new(1);

/// An open event subscription and what its client said it is.
struct Subscriber {
    id: u64,
    kind: ClientKind,
    /// The client said what it is. Only these get `server.clients_changed`: an older client
    /// cannot parse the event and would resync in a loop.
    declared: bool,
    /// It asked for `run_events` ([`Event::RunEvents`], #692).
    runs: bool,
    /// It shows the confirmations of agents' writes (#615).
    confirms: bool,
    tx: Sender<Event>,
}

/// Sends the event to the subscribers that declared a client, dropping the ones that went away.
fn notify_declared(subs: &mut Vec<Subscriber>, event: &Event) {
    subs.retain(|s| !s.declared || s.tx.send(event.clone()).is_ok());
}

pub(crate) struct Shared {
    inner: Mutex<Inner>,
    subscribers: Mutex<Vec<Subscriber>>,
    /// The run files followed for the subscriptions with `run_events`. Taken before
    /// `subscribers`, so a new subscription gets the replay and then every later event once.
    runs: Mutex<runs::Runs>,
    /// The repositories of the space and terminal directories, for `runs`.
    run_repos: Mutex<RepoCache>,
    /// The shared event directory ([`Server::set_events_dir`]): followed for `runs` and given to
    /// the terminals as `AGENT_EVENTS_DIR`.
    events_dir: Mutex<Option<PathBuf>>,
    /// The transcript readers of `agent.transcript`, per terminal and follower.
    transcripts: Mutex<HashMap<(String, String), Followed>>,
    /// The worktrees of workers that are removed when their work is over (#1556).
    finished: finished::Finished,
    /// The open `agent.confirm` requests (#615): the answer of the app goes to the waiting one.
    confirms: confirm::Confirms,
    next_id: AtomicU64,
    socket: PathBuf,
    state_file: PathBuf,
    /// Writes the history logs of the terminals (#973).
    history: Arc<history::History>,
    /// When the user config was last read for `terminalHistory` (#1196).
    history_read: Mutex<Option<Instant>>,
    scrollback: usize,
    home: Option<PathBuf>,
    /// The limit readings per account and where they come from (ADR 0033, #1509).
    limits: limits::Limits,
    /// The sleep inhibitor of `agents.keepAwake` (#987).
    awake: awake::KeepAwake,
    /// `agents.silentAfter` in minutes with the time it was read (#898).
    silent_after: Mutex<Option<(Instant, u64)>>,
    /// The last agent status seen per terminal, so a notification goes out once (#1017).
    notified: Mutex<notify::Seen>,
    /// This `Shared`, for the threads `notify` starts from `publish`.
    me: std::sync::OnceLock<std::sync::Weak<Shared>>,
    /// The process table `terminal.list` reads the memory of terminals from (#971).
    processes: Mutex<memory::Cache>,
    /// The listening ports of terminals and the ones each was last listed with (#1375).
    ports: Mutex<ports::Cache>,
    /// The sampled history and peaks of the terminals' memory and CPU load (#1609).
    resources: Mutex<resources::Sampler>,
    /// What `terminal.list` reads processes and ports with; tests set their own.
    readers: RwLock<Arc<dyn memory::Readers>>,
    /// The delayed write of `server.json`.
    later: persist::Later,
    pty_host: PtyHost,
    /// What `repo.ensure` clones with: the real `gh`, or a fake set by tests ([`Server::set_gh`]).
    gh: RwLock<Arc<dyn repos::Gh>>,
    /// What `repo.list` and `repo.clone` list Azure DevOps with ([`Server::set_az`]).
    az: RwLock<Arc<dyn poimen_core::azure_devops::Runner + Send + Sync>>,
    /// What `repo.clone` clones Azure DevOps repositories with ([`Server::set_git`]).
    git: RwLock<Arc<dyn poimen_core::repo_list::GitRunner>>,
    /// The scheduler's wall clock in milliseconds; tests set their own ([`Server::set_clock`]).
    clock: RwLock<Arc<dyn Fn() -> u64 + Send + Sync>>,
    /// How long a resumed agent has to report before the resume counts as failed, milliseconds
    /// (#904); tests shorten it with [`Server::set_resume_timeout`].
    resume_timeout_ms: AtomicU64,
    /// The scheme colors for terminal queries, shared with every terminal's stream.
    colors: Arc<RwLock<Colors>>,
    /// Run once the terminals are ended after `server.shutdown`; the binary exits the process.
    on_shutdown: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    /// Set by `server.shutdown` once the terminal list is written: this server ended its
    /// terminals or let their hosts go to the next one, and never writes `server.json` again.
    stopped: AtomicBool,
    /// Set by the first `server.shutdown`: a later one only answers.
    shutting_down: AtomicBool,
    /// The terminals and layouts that start right now, without `inner`.
    starts: terminal_start::Starts,
    /// The locks next to the socket and in the state directory, held until `server.shutdown` is
    /// done.
    server_lock: Mutex<Option<lock_file::Held>>,
    /// The watches of `scripts.list` (#1097) and the safe outputs of local gh-aw runs (#1889).
    scripts: scripts::State,
    /// The server key, the paired devices and their sessions (ADR 0037).
    devices: Arc<devices::Devices>,
}

impl Shared {
    /// Sends the event to every subscriber, dropping the ones that went away. Called with the
    /// `inner` lock held, so events arrive in the order the changes happened. Lock order: `awake`,
    /// `inner`, `subscribers`; `runs` before `subscribers`, which takes neither `awake` nor `inner`.
    fn publish(&self, event: Event) {
        self.notify_event(&event);
        self.finished.observe(&event);
        lock(&self.subscribers).retain(|s| s.tx.send(event.clone()).is_ok());
    }

    /// The kinds of the subscribed clients, sorted.
    fn client_kinds(&self) -> Vec<ClientKind> {
        let mut kinds: Vec<_> = lock(&self.subscribers).iter().map(|s| s.kind).collect();
        kinds.sort();
        kinds
    }

    /// Registers a subscription and tells the others; the new one learns from `ping`. One that
    /// asks for `runs` first gets the events of the followed runs from the start.
    fn add_subscriber(
        &self,
        kind: ClientKind,
        declared: bool,
        runs: bool,
        confirms: bool,
        tx: Sender<Event>,
    ) -> u64 {
        let id = NEXT_SUBSCRIBER.fetch_add(1, Ordering::Relaxed);
        // Held until the subscription is listed, so no run event falls between the two.
        let followed = runs.then(|| lock(&self.runs));
        if let Some(followed) = &followed {
            for event in followed.replay() {
                let _ = tx.send(event);
            }
        }
        let mut subs = lock(&self.subscribers);
        self.announce_awake(&tx, declared);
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
        id
    }

    /// Drops a subscription (ending its event loop) and tells the rest.
    fn remove_subscriber(&self, id: u64) {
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

    /// Publishes the events of a layout change and saves the layout when there were any.
    fn apply(&self, inner: &Inner, events: Vec<Event>) {
        if events.is_empty() {
            return;
        }
        for event in events {
            self.publish(event);
        }
        self.persist(inner);
    }

    fn new_id(&self, prefix: &str) -> String {
        format!("{prefix}{}", self.next_id.fetch_add(1, Ordering::Relaxed))
    }

    /// An id nobody can guess (confirmations, #615): the counter and a random part.
    fn secret_id(&self, prefix: &str) -> String {
        use std::hash::{BuildHasher, Hasher};
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(self.next_id.load(Ordering::Relaxed));
        format!("{}-{:016x}", self.new_id(prefix), h.finish())
    }

    /// One line in `server.log` and on stderr.
    pub(crate) fn log(&self, component: &str, message: &str) {
        log::line(&log::path(&self.state_file), component, message);
    }

    /// Expires the tokens whose TTL is up and tells the subscribers.
    pub(crate) fn expire_tokens(&self) {
        let now = Instant::now();
        let mut inner = lock(&self.inner);
        let mut changed = false;
        for entry in &mut inner.terminals {
            if entry.expire_tokens(now) {
                changed = true;
                self.publish(Event::TerminalTokensChanged {
                    terminal_id: entry.info.id.clone(),
                    tokens: entry.info.tokens.clone(),
                });
            }
        }
        if changed {
            self.persist(&inner);
        }
    }

    /// The signals of a terminal's output (#681): OSC 7501 reports, new prompts, RIS. The status
    /// event is published once, and only when the visible status changed.
    pub(crate) fn output_signals(&self, terminal_id: &str, signals: Vec<emulator::Signal>) {
        let mut inner = lock(&self.inner);
        let Some(entry) = inner
            .terminals
            .iter_mut()
            .find(|t| t.info.id == terminal_id)
        else {
            return;
        };
        if entry.info.status == TerminalStatus::Exited {
            return;
        }
        let before = entry.info.agent.clone();
        for signal in signals {
            entry.apply_signal(signal, now_millis());
        }
        entry.track_status(now_millis());
        // `reported_at` alone moves with a repeated report: no event, a write at most every 10 s.
        let strip = |a: &Option<AgentInfo>| {
            a.clone().map(|mut i| {
                i.reported_at = None;
                i
            })
        };
        let agent_changed = strip(&entry.info.agent) != strip(&before);
        let time_moved = !agent_changed && entry.info.agent != before;
        let records_changed = entry.sync_records();
        if agent_changed {
            self.publish(agent_event(terminal_id, entry.info.agent.as_ref()));
        }
        if records_changed {
            self.publish(records_event(entry));
        }
        let due = time_moved
            && entry
                .agent_persisted
                .is_none_or(|at| at.elapsed() >= REPORT_PERSIST_EVERY);
        if agent_changed || records_changed || due {
            entry.agent_persisted = Some(Instant::now());
            self.persist(&inner);
        }
    }
}

type ApiResult = Result<Value, (ErrorCode, String)>;

fn not_found(what: &str, id: &str) -> (ErrorCode, String) {
    (ErrorCode::NotFound, format!("no {what} {id}"))
}

/// A bound server, ready to [`serve`](Server::serve).
pub struct Server {
    listener: Listener,
    shared: Arc<Shared>,
}

impl Server {
    /// Binds the socket (Unix: directory mode 0700, socket 0600; Windows: the named pipe and its
    /// marker file), replacing a stale entry, and loads the persisted spaces. Fails with
    /// [`StartError::AlreadyRunning`] when a server answers, [`StartError::StateInUse`] when one
    /// on another socket holds the state directory.
    pub fn bind(config: Config) -> Result<Self, StartError> {
        // Held until `server.shutdown` is done (see `lock_file`).
        let locks = lock_file::acquire(&config.socket, &config.state_file)?;
        let stored = store::load_or_refuse(&config.state_file)?;
        match transport::inspect(&config.socket)? {
            Entry::Missing => {}
            Entry::Other => {
                return Err(StartError::Io(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("{} exists and is not a socket", config.socket.display()),
                )));
            }
            Entry::Socket if transport::is_listening(&config.socket) => {
                return Err(StartError::AlreadyRunning(config.socket));
            }
            Entry::Socket => std::fs::remove_file(&config.socket)?,
        }
        let listener = Listener::bind(&config.socket).map_err(|e| {
            if e.kind() == io::ErrorKind::AddrInUse {
                StartError::AlreadyRunning(config.socket.clone())
            } else {
                StartError::Io(e)
            }
        })?;
        let log_file = log::path(&config.state_file);
        log::prune_old(
            &host::endpoint_for(&config.socket, "x")
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default(),
            log::HOST_LOG_AGE,
        );
        log::line(
            &log_file,
            "server",
            &format!(
                "started, version {}, protocol {}, pid {}",
                env!("CARGO_PKG_VERSION"),
                PROTOCOL_VERSION,
                std::process::id()
            ),
        );
        let history = history::start_after_sweep(&config, &stored, &log_file);
        let shared = Arc::new(Shared {
            inner: Mutex::new(Inner {
                layout: stored.layout,
                terminals: Vec::new(),
                schedules: scheduler::State::load(stored.schedules),
            }),
            subscribers: Mutex::new(Vec::new()),
            runs: Mutex::default(),
            run_repos: Mutex::default(),
            events_dir: Mutex::new(agent_events::shared_dir_here()),
            transcripts: Mutex::default(),
            finished: finished::Finished::load(&config.state_file),
            devices: Arc::new(devices::Devices::load(&config.state_file, |m| {
                log::line(&log_file, "devices", m);
            })),
            limits: limits::Limits::load(&config.state_file),
            confirms: confirm::Confirms::default(),
            next_id: AtomicU64::new(stored.next_id.max(history.next_id())),
            socket: config.socket,
            history,
            history_read: Mutex::new(None),
            scripts: scripts::State::load(&config.state_file),
            state_file: config.state_file,
            scrollback: config.scrollback,
            home: config.home,
            awake: awake::KeepAwake::default(),
            silent_after: Mutex::new(None),
            notified: Mutex::new(Default::default()),
            me: std::sync::OnceLock::new(),
            processes: Mutex::new(memory::Cache::default()),
            ports: Mutex::default(),
            resources: Mutex::default(),
            readers: RwLock::new(Arc::new(memory::SystemReaders)),
            later: persist::Later::default(),
            pty_host: config.pty_host,
            gh: RwLock::new(Arc::new(repos::SystemGh)),
            az: RwLock::new(Arc::new(poimen_core::azure_devops::SystemRunner)),
            git: RwLock::new(Arc::new(poimen_core::repo_list::SystemGit)),
            clock: RwLock::new(Arc::new(now_millis)),
            resume_timeout_ms: AtomicU64::new(hibernate::RESUME_TIMEOUT.as_millis() as u64),
            colors: Arc::default(),
            on_shutdown: Mutex::new(None),
            stopped: AtomicBool::new(false),
            shutting_down: AtomicBool::new(false),
            starts: terminal_start::Starts::default(),
            server_lock: Mutex::new(Some(locks)),
        });
        let _ = shared.me.set(Arc::downgrade(&shared));
        shared.refresh_history(Instant::now());
        {
            // Under the lock, so an adopted host whose child has ended meanwhile reports its exit
            // only once its terminal is in the list.
            let mut guard = lock(&shared.inner);
            let inner = &mut *guard;
            adopt::adopt_terminals(&shared, inner, stored.terminals);
            // The leaves of terminals that did not come back, their splits and empty tabs go (#510).
            let live: Vec<tabs::Live<'_>> = inner
                .terminals
                .iter()
                .map(|t| tabs::Live {
                    id: &t.info.id,
                    space_id: &t.info.space_id,
                    name: &t.info.name,
                })
                .collect();
            inner
                .layout
                .reconcile(&live, &mut |prefix| shared.new_id(prefix));
            shared.restore_grants(inner, stored.grants, now_millis());
            shared.persist(inner);
        }
        Ok(Self { listener, shared })
    }

    pub fn socket(&self) -> &Path {
        &self.shared.socket
    }

    /// Sets what runs after a `server.shutdown` ended the terminals and removed the socket; the
    /// `poimen-server` binary exits the process there. Without it the server only stops serving
    /// its terminals (tests use this to observe a shutdown without ending their process).
    pub fn on_shutdown(&self, f: impl FnOnce() + Send + 'static) {
        *lock(&self.shared.on_shutdown) = Some(Box::new(f));
    }

    /// Accepts connections forever, one thread each.
    pub fn serve(self) {
        let shared = Arc::clone(&self.shared);
        thread::spawn(move || {
            loop {
                thread::sleep(TOKEN_SWEEP);
                shared.expire_tokens();
                shared.refresh_history(Instant::now());
                shared.mark_silent(now_millis(), shared.silent_after(Instant::now()));
            }
        });
        let hibernation = Arc::clone(&self.shared);
        thread::spawn(move || {
            loop {
                thread::sleep(hibernate::SWEEP);
                hibernation.hibernate_sweep(now_millis());
                resources::ensure(&hibernation);
                hibernation.file_sweep();
            }
        });
        awake::spawn_sweeper(&self.shared);
        limits::spawn_poller(&self.shared);
        finished::spawn_sweeper(&self.shared);
        scheduler::spawn_sweeper(&self.shared);
        relay_client::spawn(&self.shared);
        reports::spawn_sweeper(&self.shared);
        let runs = Arc::clone(&self.shared);
        thread::spawn(move || {
            loop {
                thread::sleep(runs::POLL);
                runs.follow_runs();
            }
        });
        for stream in self.listener.incoming() {
            match stream {
                Ok(stream) => {
                    let shared = Arc::clone(&self.shared);
                    let local = ConnectionContext::LOCAL;
                    thread::spawn(move || connection::handle_connection(&shared, stream, &local));
                }
                Err(e) => self.shared.log("server", &format!("accept failed: {e}")),
            }
        }
    }
}

fn write_line(writer: &mut Conn, text: &str) -> io::Result<()> {
    writer.write_all(text.as_bytes())?;
    writer.flush()
}

fn send<T: serde::Serialize>(writer: &mut Conn, value: &T) -> io::Result<()> {
    write_line(writer, &line_of(value))
}

fn parsed<T: for<'de> serde::Deserialize<'de>>(
    request: &Request,
) -> Result<T, (ErrorCode, String)> {
    proto::params(request).map_err(|r| {
        let e = r.error.expect("params errors carry an error");
        (e.code, e.message)
    })
}

fn dispatch(
    shared: &Arc<Shared>,
    request: &Request,
    ctx: Option<&Attachment>,
    conn: &ConnectionContext,
) -> ApiResult {
    conn.check(&request.method)?;
    match request.method.as_str() {
        "ping" => Ok(json!(PingResult {
            version: env!("CARGO_PKG_VERSION").to_string(),
            protocol: PROTOCOL_VERSION,
            pid: std::process::id(),
            clients: shared.client_kinds(),
        })),
        "machine.check" => Ok(json!(check::run(
            &check::System,
            env!("CARGO_PKG_VERSION"),
            PROTOCOL_VERSION,
            proto::CHANNEL,
        ))),
        "run.command" | "sandbox.allow" => runs::dispatch(shared, request),
        "agent.transcript" => agent_transcript(shared, parsed(request)?),
        "agent.prompt" => agent_prompt::agent_prompt(shared, parsed(request)?),
        "agent.answer" => agent_answer::agent_answer(shared, &conn.role, parsed(request)?),
        m if confirm::handles(m) => confirm::dispatch(shared, request),
        m if m.starts_with("device.") => devices::dispatch(m, shared, request),
        m if m.starts_with("repo.") => repo_requests::dispatch(m, shared, request),
        "worktree.create" => worktree_create(shared, parsed(request)?),
        "worktree.cleanup" => worktree_cleanup(shared, parsed(request)?),
        m if m.starts_with("schedule.") => scheduler::dispatch(shared, request),
        "file.write" => file_write::file_write(shared, parsed(request)?),
        m if m.starts_with("scripts.") => scripts::dispatch(shared, request),
        "space.list" => {
            let inner = lock(&shared.inner);
            Ok(json!(SpaceList {
                spaces: inner.layout.spaces.clone(),
                tabs: inner.layout.tabs.clone(),
            }))
        }
        "space.create" => space_create(shared, parsed(request)?),
        "space.apply_layout" => space_apply_layout(shared, parsed(request)?),
        "space.rename" => space_ops::space_rename(shared, parsed(request)?),
        "space.set_status" => space_ops::space_set_status(shared, parsed(request)?),
        "space.close" => space_ops::space_close(shared, parsed(request)?),
        "terminal.list" => memory::terminal_list(shared, parsed(request)?),
        "terminal.processes" => processes::terminal_processes(shared, parsed(request)?),
        m if m.starts_with("limits.") => limits::dispatch(shared, request),
        "terminal.resources" => resources::terminal_resources(shared, parsed(request)?),
        "terminal.create" => terminal_create(shared, parsed(request)?),
        "terminal.rename" => tab_ops::terminal_rename(shared, parsed(request)?),
        "terminal.mark_seen" => agent_state::mark_seen(shared, parsed(request)?),
        "terminal.close" => tab_ops::terminal_close(shared, parsed(request)?),
        "tab.create" => tab_ops::tab_create(shared, parsed(request)?),
        "tab.rename" => tab_ops::tab_rename(shared, parsed(request)?),
        "tab.close" => tab_ops::tab_close(shared, parsed(request)?),
        "tab.move" => tab_ops::tab_move(shared, parsed(request)?),
        "tab.split" => tab_split::tab_split(shared, parsed(request)?),
        "tab.resize_split" => tab_ops::tab_resize_split(shared, parsed(request)?),
        "tab.focus" => tab_ops::tab_focus(shared, parsed(request)?),
        "server.shutdown" => shutdown::server_shutdown(shared, parsed(request)?),
        "server.set_colors" => hex_color::server_set_colors(shared, parsed(request)?),
        "terminal.report_agent" => limits::report_agent(shared, parsed(request)?),
        "terminal.report_model" => shared.terminal_report_model(parsed(request)?),
        "terminal.set_account" => shared.set_account(parsed(request)?),
        "terminal.report_sandbox" => shared.report_sandbox(parsed(request)?),
        m if reports::METHODS.contains(&m) => reports::dispatch(m, shared, request),
        "terminal.report_tokens" => terminal_report_tokens(shared, parsed(request)?),
        "terminal.clear_tokens" => terminal_clear_tokens(shared, parsed(request)?),
        m if input::METHODS.contains(&m) => input::dispatch(m, shared, request, ctx),
        other => Err((ErrorCode::UnknownMethod, format!("unknown method {other}"))),
    }
}

fn require_name(name: &str) -> Result<String, (ErrorCode, String)> {
    let name = name.trim();
    if name.is_empty() {
        Err((ErrorCode::InvalidParams, "name must not be empty".into()))
    } else {
        Ok(name.to_string())
    }
}
