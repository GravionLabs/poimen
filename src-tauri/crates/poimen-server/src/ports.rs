//! Listening TCP ports per terminal (#1375): the sockets in `LISTEN` state that the child of a
//! PTY host and its descendants hold.
//!
//! Read like [`crate::memory`]: on request (`terminal.list`), kept for [`MAX_AGE`], never by a
//! poll, only for running terminals. The process tree comes from the `ps` table of `memory.rs`;
//! the sockets from `/proc` on Linux (`/proc/net/tcp*` matched to the socket inodes in
//! `/proc/<pid>/fd`) and from `lsof -iTCP -sTCP:LISTEN -nP -F pn` on macOS. Elsewhere (Windows)
//! the value stays absent. A process that runs an agent CLI (by command name) is left out: its own
//! loopback sockets are no port of the terminal (#1800); what it starts is.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::{Duration, Instant};

use crate::memory;

/// How old the ports may be before `terminal.list` reads them again.
pub(crate) const MAX_AGE: Duration = Duration::from_secs(10);

/// Child pid of a terminal's host to the sorted listening ports of its process tree.
pub(crate) type Ports = HashMap<u32, Vec<u16>>;

/// The ports read last, when, and the ports each terminal was last listed with.
#[derive(Default)]
pub(crate) struct Cache {
    read: Option<(Instant, Option<Ports>)>,
    /// Terminal id to the ports a list last saw, so a change is published once.
    seen: HashMap<String, Vec<u16>>,
}

impl Cache {
    /// The ports, read again when they are older than [`MAX_AGE`] at `now`. A failed read keeps
    /// the last ones (`None` when there never were any) and counts as a read.
    pub fn ports(&mut self, now: Instant, read: impl FnOnce() -> Option<Ports>) -> Option<&Ports> {
        let fresh =
            matches!(&self.read, Some((at, _)) if now.saturating_duration_since(*at) < MAX_AGE);
        if !fresh {
            let ports = read().or_else(|| self.read.take().and_then(|(_, p)| p));
            self.read = Some((now, ports));
        }
        self.read.as_ref().and_then(|(_, p)| p.as_ref())
    }

    /// Makes the next [`Cache::ports`] read again.
    #[cfg(test)]
    pub fn expire(&mut self) {
        if let Some((at, _)) = &mut self.read {
            *at = at.checked_sub(MAX_AGE).expect("an instant");
        }
    }

    /// Records the ports a list gives terminal `id` (`None`: not running or unknown) and tells
    /// whether they differ from the last ones. A terminal seen without ports counts as none.
    pub fn changed(&mut self, id: &str, ports: Option<&[u16]>) -> bool {
        let now = ports.unwrap_or_default();
        let before = self.seen.get(id).map(Vec::as_slice).unwrap_or_default();
        let changed = now != before;
        if now.is_empty() {
            self.seen.remove(id);
        } else if changed {
            self.seen.insert(id.to_owned(), now.to_vec());
        }
        changed
    }

    /// Forgets the terminals that are no longer listed.
    pub fn retain(&mut self, ids: &HashSet<&str>) {
        self.seen.retain(|id, _| ids.contains(id.as_str()));
    }
}

/// Reads the process table and the listening sockets once and gives the ports of each root.
/// `None` where either cannot be read (Windows, no `ps`).
pub(crate) fn read_ports(roots: &[u32]) -> Option<Ports> {
    if roots.is_empty() {
        return Some(Ports::new());
    }
    let rows = crate::processes::ps_rows()?;
    let table: memory::Table = rows.iter().map(|(pid, row)| (*pid, row.proc)).collect();
    let trees: Vec<(u32, Vec<u32>)> = roots
        .iter()
        .filter_map(|root| {
            let tree = memory::tree(&table, *root)?;
            Some((*root, without_agents(tree, &rows)))
        })
        .collect();
    let pids: HashSet<u32> = trees.iter().flat_map(|(_, t)| t.iter().copied()).collect();
    let listeners = read_listeners(&pids)?;
    Some(ports_of_trees(&trees, &listeners))
}

/// Executable names of the agent CLIs. The process of an agent holds loopback sockets of its
/// own (#1800) that are no port of the terminal; what it starts is.
const AGENT_COMMANDS: [&str; 5] = ["claude", "copilot", "codex", "gemini", "opencode"];

/// `tree` without the processes that run an agent CLI (matched by their command name, as the
/// hooks report no pid); their descendants stay.
pub(crate) fn without_agents(
    mut tree: Vec<u32>,
    rows: &HashMap<u32, crate::processes::Row>,
) -> Vec<u32> {
    tree.retain(|pid| {
        rows.get(pid)
            .is_none_or(|row| !AGENT_COMMANDS.contains(&row.command.as_str()))
    });
    tree
}

/// The sorted ports of each tree from the ports per pid.
pub(crate) fn ports_of_trees(
    trees: &[(u32, Vec<u32>)],
    listeners: &HashMap<u32, BTreeSet<u16>>,
) -> Ports {
    trees
        .iter()
        .map(|(root, pids)| {
            let ports: BTreeSet<u16> = pids
                .iter()
                .filter_map(|pid| listeners.get(pid))
                .flatten()
                .copied()
                .collect();
            (*root, ports.into_iter().collect())
        })
        .collect()
}

/// The listening ports of each of `pids`.
#[cfg(target_os = "linux")]
fn read_listeners(pids: &HashSet<u32>) -> Option<HashMap<u32, BTreeSet<u16>>> {
    let mut by_inode = HashMap::new();
    let mut any = false;
    for file in ["/proc/net/tcp", "/proc/net/tcp6"] {
        if let Ok(text) = std::fs::read_to_string(file) {
            any = true;
            by_inode.extend(parse_proc_net_tcp(&text));
        }
    }
    if !any {
        return None;
    }
    let mut out = HashMap::new();
    for pid in pids {
        let Ok(fds) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
            continue;
        };
        let ports: BTreeSet<u16> = fds
            .flatten()
            .filter_map(|fd| std::fs::read_link(fd.path()).ok())
            .filter_map(|link| socket_inode(&link.to_string_lossy()))
            .filter_map(|inode| by_inode.get(&inode).copied())
            .collect();
        if !ports.is_empty() {
            out.insert(*pid, ports);
        }
    }
    Some(out)
}

/// The listening ports of each of `pids`.
#[cfg(target_os = "macos")]
fn read_listeners(pids: &HashSet<u32>) -> Option<HashMap<u32, BTreeSet<u16>>> {
    let mut cmd = poimen_core::gui_path::command("lsof");
    cmd.args(["-iTCP", "-sTCP:LISTEN", "-nP", "-F", "pn"]);
    // `lsof` exits with 1 when nothing matched; its output is empty then.
    let (_, out) = poimen_core::bounded::output_within(cmd, memory::READ_LIMIT)?;
    let mut all = parse_lsof(&String::from_utf8_lossy(&out));
    all.retain(|pid, _| pids.contains(pid));
    Some(all)
}

/// No source on other systems (Windows): the value stays absent.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn read_listeners(_pids: &HashSet<u32>) -> Option<HashMap<u32, BTreeSet<u16>>> {
    None
}

/// The inode of a `/proc/<pid>/fd` link `socket:[<inode>]`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn socket_inode(link: &str) -> Option<u64> {
    link.strip_prefix("socket:[")?
        .strip_suffix(']')?
        .parse()
        .ok()
}

/// Socket inode to local port of the `LISTEN` (`0A`) lines of `/proc/net/tcp` or `tcp6`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn parse_proc_net_tcp(text: &str) -> HashMap<u64, u16> {
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.get(3) != Some(&"0A") {
                return None;
            }
            let (_, port) = f.get(1)?.rsplit_once(':')?;
            let port = u16::from_str_radix(port, 16).ok()?;
            let inode: u64 = f.get(9)?.parse().ok()?;
            (inode != 0).then_some((inode, port))
        })
        .collect()
}

/// Pid to ports of `lsof -F pn` output (`p<pid>` starts a process, `n<address>:<port>` a file).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn parse_lsof(text: &str) -> HashMap<u32, BTreeSet<u16>> {
    let mut out: HashMap<u32, BTreeSet<u16>> = HashMap::new();
    let mut pid = None;
    for line in text.lines() {
        if let Some(p) = line.strip_prefix('p') {
            pid = p.parse().ok();
        } else if let (Some(name), Some(pid)) = (line.strip_prefix('n'), pid)
            && let Some(port) = name.rsplit_once(':').and_then(|(_, p)| p.parse().ok())
        {
            out.entry(pid).or_default().insert(port);
        }
    }
    out
}

#[cfg(test)]
#[path = "ports_tests.rs"]
mod tests;
