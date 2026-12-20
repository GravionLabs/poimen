//! The persisted state (`server.json`): the spaces (name, cwd, tab order, active tab), their
//! tabs with the split trees, the id counter, and the running terminals with their hosts, so
//! the next server adopts them (ADR 0009, #604).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub use poimen_protocol::files::state_file_path;
use poimen_protocol::{AgentInfo, AgentWriteAction, GrantEndReason, Space, Tab};
use serde::{Deserialize, Serialize};

use crate::scheduler::{Alerts, Persisted, ScriptRegistration, StoredSchedule};
use crate::tabs::Layout;

fn current_version() -> u64 {
    VERSION
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    /// Absent from a file before #967 (read as today); never above [`VERSION`] when read.
    #[serde(default = "current_version")]
    version: u64,
    #[serde(default)]
    spaces: Vec<Space>,
    /// Absent from a protocol 3 file.
    #[serde(default)]
    tabs: Vec<Tab>,
    /// The next value of the id counter, so no id (a `split_id` above all) is given twice, also
    /// for nodes that were dropped since. Absent from a protocol 3 file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    next_id: Option<u64>,
    /// The running terminals; absent from a file of a server before #604 (and when none runs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    terminals: Vec<StoredTerminal>,
    /// The scheduler's state (#1000); absent without a schedule.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    schedules: Vec<StoredSchedule>,
    /// The unacknowledged alerts of the scheduler (#1308); absent while there never was one.
    #[serde(default, skip_serializing_if = "Alerts::is_unused")]
    schedule_alerts: Alerts,
    /// The registered schedules of agent scripts (#1096); absent without one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    script_schedules: Vec<ScriptRegistration>,
    /// The active scoped write grants (ADR 0018, #1453); absent without one. Kept as raw values
    /// so a grant that does not parse costs only the grants, never the spaces and terminals.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    grants: Vec<serde_json::Value>,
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
    /// The latest dispatch (#1347); survives a restart, so a stale report stays stale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) dispatch: Option<String>,
    /// The account of the agent (#1351); survives a restart, so a resume keeps it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) account: Option<String>,
    /// The last agent session seen in the terminal (#1232); kept after `/clear` or `gone`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) last_agent: Option<LastAgent>,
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
    Good(File),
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
    match serde_json::from_str::<File>(&text) {
        Ok(file) => Read::Good(file),
        Err(e) => Read::Damaged(e.to_string()),
    }
}

fn note(path: &Path, message: &str) {
    crate::log::line(&crate::log::path(path), "store", message);
}

/// Moves a file that could not be read to `<name>.damaged-<unix seconds>` (a name that is free),
/// keeps the newest [`KEEP_DAMAGED`] of those and removes the older ones.
fn set_aside(path: &Path, cause: &str) -> io::Result<()> {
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
    let moved = fs::rename(path, &target);
    match &moved {
        Ok(()) => note(
            path,
            &format!(
                "{} is damaged ({cause}), moved to {}",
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
/// empty; each case writes a line. A file of a newer version is left untouched and refused.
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
    let mut file = match read_file(path) {
        Read::Good(file) => file,
        Read::Newer(v) => return Err(newer(path, v)),
        read @ (Read::Missing | Read::Damaged(_)) => {
            let reason = match read {
                Read::Damaged(cause) => {
                    set_aside(path, &cause).map_err(|e| stuck(path, e))?;
                    "damaged"
                }
                _ => "missing",
            };
            match read_file(&backup) {
                Read::Good(mut file) => {
                    note(
                        path,
                        &format!(
                            "{} is {reason}, loaded {} without its grants",
                            path.display(),
                            backup.display()
                        ),
                    );
                    file.grants.clear();
                    file
                }
                Read::Newer(v) => return Err(newer(&backup, v)),
                Read::Damaged(cause) => {
                    set_aside(&backup, &cause).map_err(|e| stuck(&backup, e))?;
                    File::default()
                }
                Read::Missing => File::default(),
            }
        }
    };
    let layout = Layout::new(file.spaces, file.tabs);
    let ids = layout
        .ids()
        .into_iter()
        .chain(file.terminals.iter().map(|t| t.id.as_str()));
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
        },
        grants,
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

/// Makes `server.json.bak` the current `server.json` and leaves `server.json` in place: a hard
/// link, or a copy where the file system has none.
fn keep_backup(path: &Path) -> io::Result<()> {
    let backup = backup_path(path);
    match fs::remove_file(&backup) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    match fs::hard_link(path, &backup) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => match fs::copy(path, &backup) {
            Ok(_) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        },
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
