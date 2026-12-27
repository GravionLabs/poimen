//! The persisted state (`server.json`): the spaces (name, cwd, tab order, active tab), their
//! tabs with the split trees, the id counter, and the running terminals with their hosts, so
//! the next server adopts them (ADR 0009, #604).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub use poimen_protocol::files::state_file_path;
use poimen_protocol::{
    AgentInfo, AgentWriteAction, GrantEndReason, PrWatchNote, ScheduleAlert, Space, Tab,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::scheduler::{
    Alerts, Notes, Persisted, ScriptRegistration, StoredPrWatch, StoredSchedule,
};
use crate::tabs::Layout;

fn current_version() -> u64 {
    VERSION
}

/// What `server.json` holds, as it is written. [`RawFile`] is the same file as it is read.
#[derive(Default, Serialize)]
struct File {
    version: u64,
    spaces: Vec<Space>,
    tabs: Vec<Tab>,
    /// The next value of the id counter, so no id (a `split_id` above all) is given twice, also
    /// for nodes that were dropped since. Absent from a protocol 3 file.
    #[serde(skip_serializing_if = "Option::is_none")]
    next_id: Option<u64>,
    /// The running terminals; absent from a file of a server before #604 (and when none runs).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    terminals: Vec<StoredTerminal>,
    /// The scheduler's state (#1000); absent without a schedule.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    schedules: Vec<StoredSchedule>,
    /// The unacknowledged alerts of the scheduler (#1308); absent while there never was one.
    #[serde(skip_serializing_if = "Alerts::is_unused")]
    schedule_alerts: Alerts,
    /// The registered schedules of agent scripts (#1096); absent without one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    script_schedules: Vec<ScriptRegistration>,
    /// The watches of spaces on their pull requests (#2581); absent without one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pr_watches: Vec<StoredPrWatch>,
    /// The unacknowledged notes of those watches (#2586); absent while there never was one.
    #[serde(skip_serializing_if = "Notes::is_unused")]
    pr_watch_notes: Notes,
    /// The active scoped write grants (ADR 0018, #1453); absent without one. Kept as raw values
    /// so a grant that does not parse costs only the grants, never the spaces and terminals.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    grants: Vec<Value>,
}

/// [`File`] with every entry as a raw value, so an entry this version cannot parse (a newer
/// server's enum value after a downgrade) costs that entry and not the file.
#[derive(Deserialize)]
struct RawFile {
    /// Absent from a file before #967 (read as today); never above [`VERSION`] when read.
    #[serde(default = "current_version")]
    version: u64,
    #[serde(default)]
    spaces: Vec<Value>,
    /// Absent from a protocol 3 file.
    #[serde(default)]
    tabs: Vec<Value>,
    #[serde(default)]
    next_id: Option<u64>,
    #[serde(default)]
    terminals: Vec<Value>,
    #[serde(default)]
    schedules: Vec<Value>,
    #[serde(default)]
    schedule_alerts: Option<Value>,
    #[serde(default)]
    script_schedules: Vec<Value>,
    #[serde(default)]
    pr_watches: Vec<Value>,
    #[serde(default)]
    pr_watch_notes: Option<Value>,
    #[serde(default)]
    grants: Vec<Value>,
}

/// An entry of a file that did not parse.
struct Dropped {
    kind: &'static str,
    raw: Value,
    cause: String,
}

impl Dropped {
    fn text(&self, key: &str) -> Option<&str> {
        self.raw.get(key)?.as_str()
    }

    /// The id of a space, tab or terminal, the key of a schedule, the path of a script.
    fn id(&self) -> Option<&str> {
        ["id", "tab_id", "key", "path"]
            .iter()
            .find_map(|key| self.text(key))
    }
}

/// A file with what could be read of it.
struct Parsed {
    file: File,
    dropped: Vec<Dropped>,
    /// What else changed so that the rest fits together, a line each.
    repairs: Vec<String>,
}

/// The entries that parse; the others go to `dropped`.
fn entries<T: DeserializeOwned>(
    kind: &'static str,
    raw: Vec<Value>,
    dropped: &mut Vec<Dropped>,
) -> Vec<T> {
    raw.into_iter()
        .filter_map(|raw| match T::deserialize(&raw) {
            Ok(entry) => Some(entry),
            Err(e) => {
                let cause = e.to_string();
                dropped.push(Dropped { kind, raw, cause });
                None
            }
        })
        .collect()
}

/// A numbered list (`seq`, `list`: the alerts of the scheduler, the notes of the watches)
/// without the entries of `list` that do not parse; the counter beside them stays, so no `seq`
/// is given twice.
fn numbered<T: DeserializeOwned + Default, E: DeserializeOwned>(
    [kind, all]: [&'static str; 2],
    raw: Option<Value>,
    dropped: &mut Vec<Dropped>,
) -> T {
    let Some(mut raw) = raw else {
        return T::default();
    };
    if let Some(list) = raw.get_mut("list").and_then(Value::as_array_mut) {
        list.retain(|entry| match E::deserialize(entry) {
            Ok(_) => true,
            Err(e) => {
                dropped.push(Dropped {
                    kind,
                    raw: entry.clone(),
                    cause: e.to_string(),
                });
                false
            }
        });
    }
    entries(all, vec![raw], dropped).pop().unwrap_or_default()
}

impl Parsed {
    fn new(raw: RawFile) -> Self {
        let mut dropped = Vec::new();
        let file = File {
            version: raw.version,
            spaces: entries("space", raw.spaces, &mut dropped),
            tabs: entries("tab", raw.tabs, &mut dropped),
            next_id: raw.next_id,
            terminals: entries("terminal", raw.terminals, &mut dropped),
            schedules: entries("schedule", raw.schedules, &mut dropped),
            schedule_alerts: numbered::<_, ScheduleAlert>(
                ["schedule alert", "schedule alerts"],
                raw.schedule_alerts,
                &mut dropped,
            ),
            script_schedules: entries("script schedule", raw.script_schedules, &mut dropped),
            pr_watches: entries("pull request watch", raw.pr_watches, &mut dropped),
            pr_watch_notes: numbered::<_, PrWatchNote>(
                ["pull request watch note", "pull request watch notes"],
                raw.pr_watch_notes,
                &mut dropped,
            ),
            grants: raw.grants,
        };
        let mut parsed = Self {
            file,
            dropped,
            repairs: Vec::new(),
        };
        if !parsed.dropped.is_empty() {
            parsed.repair();
        }
        parsed
    }

    /// Makes the rest fit together: the tabs of a dropped space go, and so do the dropped tabs
    /// from the lists of the spaces. A terminal of a dropped space keeps a bare space under the
    /// same id, since the adoption ends the process of a terminal that has none; one without a
    /// tab gets a tab of its own there ([`Layout::reconcile`]).
    fn repair(&mut self) {
        let File {
            spaces,
            tabs,
            terminals,
            ..
        } = &mut self.file;
        tabs.retain(|tab| {
            let kept = spaces.iter().any(|s| s.id == tab.space_id);
            if !kept {
                self.repairs.push(format!(
                    "tab {} is dropped with its space {}",
                    tab.tab_id, tab.space_id
                ));
            }
            kept
        });
        for space in spaces.iter_mut() {
            space.tabs.retain(|id| tabs.iter().any(|t| t.tab_id == *id));
            space.active_tab = space.active_tab.take().filter(|id| space.tabs.contains(id));
        }
        let lost: Vec<&Dropped> = self.dropped.iter().filter(|d| d.kind == "space").collect();
        if lost.is_empty() {
            return;
        }
        for terminal in terminals.iter() {
            if spaces.iter().any(|s| s.id == terminal.space_id) {
                continue;
            }
            let raw = lost.iter().find(|d| d.id() == Some(&terminal.space_id));
            let text = |key| raw.and_then(|d| d.text(key));
            spaces.push(Space {
                id: terminal.space_id.clone(),
                name: text("name").unwrap_or("recovered").to_owned(),
                cwd: text("cwd").unwrap_or(&terminal.cwd).to_owned(),
                ..Default::default()
            });
            self.repairs.push(format!(
                "space {} is kept with only its name and directory for terminal {}",
                terminal.space_id, terminal.id
            ));
        }
    }
}

/// A confirmed grant as the next server needs it (ADR 0018 amendment, #1453). An unknown field
/// (a newer server's, which might narrow the grant) makes the grants unreadable, not wider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StoredGrant {
    pub(crate) id: String,
    /// The lead terminal.
    pub(crate) lead: String,
    pub(crate) spaces: Vec<String>,
    pub(crate) tools: Vec<AgentWriteAction>,
    pub(crate) max_agents: u32,
    /// The grant covers worktree starts (#1451); absent when it does not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) worktrees: bool,
    /// Milliseconds since the epoch, by the wall clock.
    pub(crate) expires_at: u64,
    /// Set on a grant that ended (#1454): kept only to tell a lead why, never restored as active.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) ended: Option<GrantEndReason>,
}

/// A running terminal as the next server needs it to adopt the host: who it is, where its host listens, and what the server keeps beside the grid (size, agent status, tokens).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StoredTerminal {
    pub(crate) id: String,
    pub(crate) space_id: String,
    pub(crate) name: String,
    pub(crate) cwd: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) program: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) args: Vec<String>,
    /// [`poimen_protocol::Terminal::from_command`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) from_command: bool,
    /// The size last set (by the controller, or at create); the host's `hello` has the PTY's.
    pub(crate) cols: u16,
    pub(crate) rows: u16,
    /// The endpoint of the terminal's `poimen-pty-host`.
    pub(crate) endpoint: PathBuf,
    /// The `seq` of the last output record read from the host when the list was written. A host
    /// behind it is another one.
    #[serde(default)]
    pub(crate) seq: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) agent: Option<AgentInfo>,
    /// `agent` is the status the program reported with OSC 7501 (#681); `hook_agent` is the
    /// status of the hooks meanwhile.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) osc: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) hook_agent: Option<AgentInfo>,
    /// The `seq` of the last accepted agent report, so a stale report stays dropped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) agent_seq: Option<u64>,
    /// The child records of OSC 7501 reports with an `id` (#684), as reported.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) records: Vec<poimen_protocol::ChildRecord>,
    /// The terminal's process was started through a sandbox (ADR 0044), which `program` and
    /// `args` do not name: a new process for it would run unsandboxed, so none is started.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) sandboxed: bool,
    /// The socket of that sandbox and what its processes may do; opened again after a restart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) access: Option<crate::sandbox::Access>,
    /// The terminal whose sandboxed process started this one, which may type into it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) boxed_by: Option<String>,
    /// The profile it runs under ([`poimen_protocol::Terminal::sandbox`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) sandbox: Option<String>,
    /// The agent was hibernated (ADR 0014, #903); it survives a restart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) hibernated: Option<poimen_protocol::Hibernated>,
    /// The terminal whose agent started this one (#982); survives a restart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) started_by: Option<String>,
    /// The agent-events run and task of a scripted session (#744); survive a restart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) run: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) task: Option<String>,
    /// The agent's `report_done` (#980); survives a restart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) report: Option<poimen_protocol::report::AgentReport>,
    /// The check of that report; a running one goes on after a restart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) verify: Option<poimen_protocol::verify::Verify>,
    /// The latest dispatch (#1347); survives a restart, so a stale report stays stale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) dispatch: Option<String>,
    /// The account of the agent (#1351); survives a restart, so a resume keeps it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) account: Option<String>,
    /// The last agent session seen in the terminal (#1232); kept after `/clear` or `gone`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) last_agent: Option<LastAgent>,
    /// The command `setupPolicy: "wait"` still holds back; a restarted server waits on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) held: Option<crate::held::HeldCommand>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) tokens: Vec<StoredToken>,
}

/// What a resume of an agent needs after its terminal's host is gone (#1232): the latest
/// session id wins. Not on the wire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LastAgent {
    pub(crate) agent: String,
    pub(crate) session_id: String,
    pub(crate) cwd: String,
}

/// A token with its owner and the end of its TTL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StoredToken {
    pub(crate) name: String,
    pub(crate) value: String,
    pub(crate) source: String,
    /// When the TTL runs out, milliseconds since the epoch; `None`: no TTL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) expires_at_ms: Option<u64>,
}

/// What [`load`] read.
#[derive(Debug, Default)]
pub(crate) struct Stored {
    pub(crate) layout: Layout,
    /// The first id counter value that collides with nothing ever given out.
    pub(crate) next_id: u64,
    /// The terminals that ran when the file was written.
    pub(crate) terminals: Vec<StoredTerminal>,
    pub(crate) schedules: Persisted,
    /// The grants of the current file; none when it was damaged, missing or any grant in it does
    /// not parse (never a part of them, never the backup's, which may predate a revocation).
    pub(crate) grants: Vec<StoredGrant>,
    /// A file could not be read, or not all of it: terminals may be missing from the list.
    pub(crate) damaged: bool,
}

/// The version of the file this server writes and the highest it reads.
pub(crate) const VERSION: u64 = 1;
/// How many `server.json.damaged-<unix seconds>` files are kept.
const KEEP_DAMAGED: usize = 3;

/// A state file written by a newer server: this one neither reads nor writes it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Newer {
    pub(crate) file: PathBuf,
    pub(crate) found: u64,
    pub(crate) known: u64,
    /// Set instead of the versions when a damaged file could not be moved aside: a save would
    /// overwrite the good copy with it, so the server does not start.
    pub(crate) stuck: Option<String>,
}

impl std::fmt::Display for Newer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(cause) = &self.stuck {
            return write!(
                f,
                "{} is damaged and could not be moved aside: {cause}",
                self.file.display()
            );
        }
        write!(
            f,
            "{} has version {}, this poimen-server knows version {}; update poimen-server, nothing was changed",
            self.file.display(),
            self.found,
            self.known
        )
    }
}

/// [`load`] for the start: a file of a newer version is an `InvalidData` error whose message is
/// also written to `server.log` (the line the app shows as the start failure). Called before the
/// socket is touched, so a refused start leaves no stale entry.
pub(crate) fn load_or_refuse(path: &Path) -> io::Result<Stored> {
    load(path).map_err(|newer| {
        let message = newer.to_string();
        let now = poimen_protocol::files::utc_now();
        crate::log::append(
            &crate::log::path(path),
            &format!("{now} server refusing to start: {message}"),
        );
        io::Error::new(io::ErrorKind::InvalidData, message)
    })
}

/// The name of the previous copy: `server.json.bak`.
fn backup_path(path: &Path) -> PathBuf {
    with_suffix(path, ".bak")
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

enum Read {
    Missing,
    Good(Box<Parsed>),
    Newer(u64),
    Damaged(String),
}

fn read_file(path: &Path) -> Read {
    #[derive(Deserialize)]
    struct Probe {
        version: Option<u64>,
    }
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Read::Missing,
        Err(e) => return Read::Damaged(e.to_string()),
    };
    match serde_json::from_str::<Probe>(&text) {
        Ok(Probe { version: Some(v) }) if v > VERSION => return Read::Newer(v),
        Ok(_) => {}
        Err(e) => return Read::Damaged(e.to_string()),
    }
    match serde_json::from_str::<RawFile>(&text) {
        Ok(raw) => Read::Good(Box::new(Parsed::new(raw))),
        Err(e) => Read::Damaged(e.to_string()),
    }
}

fn note(path: &Path, message: &str) {
    crate::log::line(&crate::log::path(path), "store", message);
}

/// How [`set_aside`] keeps a damaged file.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Aside {
    /// Nothing of it was read: it goes away.
    Move,
    /// A part of it was read: it also stays in place until the next save replaces it, so a start
    /// that ends before that save does not fall back to the older backup.
    Copy,
}

/// Moves or copies a file that could not be read (or not all of it) to
/// `<name>.damaged-<unix seconds>` (a name that is free), keeps the newest [`KEEP_DAMAGED`] of
/// those and removes the older ones.
fn set_aside(path: &Path, cause: &str, how: Aside) -> io::Result<()> {
    let mut seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let prefix = format!("{name}.damaged-");
    let target = loop {
        let candidate = with_suffix(path, &format!(".damaged-{seconds}"));
        if !candidate.exists() {
            break candidate;
        }
        seconds += 1;
    };
    let (moved, done) = match how {
        Aside::Move => (fs::rename(path, &target), "moved"),
        Aside::Copy => (link_or_copy(path, &target), "copied"),
    };
    match &moved {
        Ok(()) => note(
            path,
            &format!(
                "{} is damaged ({cause}), {done} to {}",
                path.display(),
                target.display()
            ),
        ),
        Err(e) => note(
            path,
            &format!(
                "{} is damaged ({cause}) and could not be moved aside: {e}",
                path.display()
            ),
        ),
    }
    moved?;
    let Some(dir) = path.parent() else {
        return Ok(());
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    let mut kept: Vec<(u64, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let secs = n.strip_prefix(&prefix)?.parse::<u64>().ok()?;
            Some((secs, e.path()))
        })
        .collect();
    kept.sort();
    while kept.len() > KEEP_DAMAGED {
        let (_, old) = kept.remove(0);
        let _ = fs::remove_file(old);
    }
    Ok(())
}

/// Reads the layout from `server.json`; a missing one falls back to `server.json.bak` (the
/// window between the two renames of [`save`]). A file that does not parse is moved aside to
/// `.damaged-<unix seconds>` (never overwritten) and the backup is tried, else the layout is
/// empty; each case writes a line. A file of which only some entries do not parse is used without
/// them, after a copy of it was set aside. A file of a newer version is left untouched and
/// refused.
pub(crate) fn load(path: &Path) -> Result<Stored, Newer> {
    let backup = backup_path(path);
    let newer = |file: &Path, found| Newer {
        file: file.to_path_buf(),
        found,
        known: VERSION,
        stuck: None,
    };
    let stuck = |file: &Path, e: io::Error| Newer {
        stuck: Some(e.to_string()),
        ..newer(file, 0)
    };
    // Sets a copy of a partly read file aside and writes what it lost.
    let accept = |from: &Path, parsed: Box<Parsed>| -> Result<(File, Vec<Dropped>), Newer> {
        let Parsed {
            file,
            dropped,
            repairs,
        } = *parsed;
        if !dropped.is_empty() {
            let cause = format!("unreadable entries: {}", dropped.len());
            set_aside(from, &cause, Aside::Copy).map_err(|e| stuck(from, e))?;
        }
        for d in &dropped {
            let (kind, id) = (d.kind, d.id().unwrap_or("without an id"));
            note(
                path,
                &format!("{kind} {id} of {} is dropped: {}", from.display(), d.cause),
            );
        }
        for repair in repairs {
            note(path, &repair);
        }
        Ok((file, dropped))
    };
    let mut damaged = false;
    let (mut file, dropped) = match read_file(path) {
        Read::Good(parsed) => accept(path, parsed)?,
        Read::Newer(v) => return Err(newer(path, v)),
        read @ (Read::Missing | Read::Damaged(_)) => {
            let reason = match read {
                Read::Damaged(cause) => {
                    set_aside(path, &cause, Aside::Move).map_err(|e| stuck(path, e))?;
                    damaged = true;
                    "damaged"
                }
                _ => "missing",
            };
            match read_file(&backup) {
                Read::Good(parsed) => {
                    let (mut file, dropped) = accept(&backup, parsed)?;
                    note(
                        path,
                        &format!(
                            "{} is {reason}, loaded {} without its grants",
                            path.display(),
                            backup.display()
                        ),
                    );
                    file.grants.clear();
                    (file, dropped)
                }
                Read::Newer(v) => return Err(newer(&backup, v)),
                Read::Damaged(cause) => {
                    set_aside(&backup, &cause, Aside::Move).map_err(|e| stuck(&backup, e))?;
                    damaged = true;
                    (File::default(), Vec::new())
                }
                Read::Missing => (File::default(), Vec::new()),
            }
        }
    };
    let layout = Layout::new(file.spaces, file.tabs);
    let ids = layout
        .ids()
        .into_iter()
        .chain(file.terminals.iter().map(|t| t.id.as_str()))
        .chain(dropped.iter().filter_map(Dropped::id));
    let next_id = next_id(ids).max(file.next_id.unwrap_or(1));
    let grants = std::mem::take(&mut file.grants)
        .into_iter()
        .map(serde_json::from_value)
        .collect::<Result<Vec<StoredGrant>, _>>()
        .unwrap_or_else(|e| {
            note(
                path,
                &format!("the grants of {} are dropped: {e}", path.display()),
            );
            Vec::new()
        });
    Ok(Stored {
        layout,
        next_id,
        terminals: file.terminals,
        schedules: Persisted {
            list: file.schedules,
            alerts: file.schedule_alerts,
            scripts: file.script_schedules,
            pr_watches: file.pr_watches,
            pr_watch_notes: file.pr_watch_notes,
        },
        grants,
        damaged: damaged || !dropped.is_empty(),
    })
}

/// Writes the layout, the id counter, the running terminals and the grants: the temp file is synced, the
/// previous `server.json` is kept as `server.json.bak`, the temp file replaces `server.json` and
/// the directory is synced (Unix). A crash leaves a readable `server.json` or `server.json.bak`.
pub(crate) fn save(
    path: &Path,
    layout: &Layout,
    next_id: u64,
    terminals: Vec<StoredTerminal>,
    schedules: impl Into<Persisted>,
    grants: &[StoredGrant],
) -> io::Result<()> {
    let schedules: Persisted = schedules.into();
    if let Some(dir) = path.parent() {
        create_private_dir(dir)?;
    }
    let text = serde_json::to_string_pretty(&File {
        version: VERSION,
        spaces: layout.spaces.clone(),
        tabs: layout.tabs.clone(),
        next_id: Some(next_id),
        terminals,
        schedules: schedules.list,
        schedule_alerts: schedules.alerts,
        script_schedules: schedules.scripts,
        pr_watches: schedules.pr_watches,
        pr_watch_notes: schedules.pr_watch_notes,
        grants: grants
            .iter()
            .map(serde_json::to_value)
            .collect::<Result<_, _>>()
            .map_err(io::Error::other)?,
    })
    .map_err(io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    write_private(&tmp, text.as_bytes())?;
    keep_backup(path)?;
    // Replaces `server.json` in one step: a process reading it meanwhile finds the old or the new
    // file, never none (the schedule tests' runner copies it at its start).
    fs::rename(&tmp, path)?;
    sync_dir(path.parent());
    Ok(())
}

/// Makes `server.json.bak` the current `server.json` and leaves `server.json` in place.
fn keep_backup(path: &Path) -> io::Result<()> {
    let backup = backup_path(path);
    match fs::remove_file(&backup) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    match link_or_copy(path, &backup) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
}

/// Gives the file a second name: a hard link, or a copy where the file system has none. A save
/// replaces `server.json` and never writes into it, so the second name keeps the old content.
fn link_or_copy(from: &Path, to: &Path) -> io::Result<()> {
    match fs::hard_link(from, to) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => fs::copy(from, to).map(|_| ()),
        done => done,
    }
}

/// Syncs the directory so the renames survive a power loss (Unix; Windows has no such call).
pub(crate) fn sync_dir(dir: Option<&Path>) {
    #[cfg(unix)]
    if let Some(dir) = dir.map(|d| {
        if d.as_os_str().is_empty() {
            Path::new(".")
        } else {
            d
        }
    }) && let Ok(handle) = fs::File::open(dir)
    {
        let _ = handle.sync_all();
    }
    #[cfg(not(unix))]
    let _ = dir;
}

/// Creates the directory (and parents) with mode 0700; an existing one is left as it is.
pub(crate) fn create_private_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
    }
    #[cfg(not(unix))]
    fs::create_dir_all(dir)
}

/// Writes the file with mode 0600 (a leftover temp file is replaced).
pub(crate) fn write_private(path: &Path, data: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let _ = fs::remove_file(path);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    file.write_all(data)?;
    file.sync_all()
}

/// The first id counter value that collides with none of the ids (`<letters><number>`, e.g.
/// `s3`, `tab4`, `split9`; others are ignored).
pub(crate) fn next_id<'a>(ids: impl IntoIterator<Item = &'a str>) -> u64 {
    ids.into_iter()
        .filter_map(|id| {
            id.trim_start_matches(|c: char| c.is_ascii_alphabetic())
                .parse::<u64>()
                .ok()
        })
        .max()
        .map_or(1, |n| n + 1)
}

#[cfg(test)]
#[path = "store_durability_tests.rs"]
mod durability;

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
