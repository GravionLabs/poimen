//! Resident memory (#971) and CPU load (#1607) per terminal: the child of a PTY host and its
//! descendants.
//!
//! One `ps -A -o pid=,ppid=,rss=,%cpu=` run (Linux procps, macOS) gives the process table; it is
//! kept for [`MAX_AGE`] and read again only by a request after that, never by a poll. Windows has
//! no such command: the values stay absent there.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use poimen_core::gui_path;
use poimen_protocol::{Event, Terminal, TerminalList, TerminalStatus};

use crate::{ApiResult, Shared, lock, ports};

/// How old the process table may be before `terminal.list` reads it again.
pub(crate) const MAX_AGE: Duration = Duration::from_secs(30);

/// One row of the process table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Proc {
    pub ppid: u32,
    /// Resident kilobytes.
    pub rss_kb: u64,
    /// `%cpu` of `ps`: percent of one core (procps: over the process's lifetime; macOS: decayed
    /// over the last minute).
    pub cpu: f64,
}

/// `pid` to its row.
pub(crate) type Table = HashMap<u32, Proc>;

/// The process table and when it was read.
#[derive(Default)]
pub(crate) struct Cache {
    read: Option<(Instant, Option<Table>)>,
}

impl Cache {
    /// The table, read again when it is older than [`MAX_AGE`] at `now`. `None` where it cannot
    /// be read; that answer is cached as well, so a missing `ps` is not retried at every list.
    pub fn table(&mut self, now: Instant, read: impl FnOnce() -> Option<Table>) -> Option<&Table> {
        let fresh =
            matches!(&self.read, Some((at, _)) if now.saturating_duration_since(*at) < MAX_AGE);
        if !fresh {
            self.read = Some((now, read()));
        }
        self.read.as_ref().and_then(|(_, t)| t.as_ref())
    }
}

/// `terminal.list`: the terminals with the memory and the CPU load (the table is read at most every
/// [`MAX_AGE`]) and the listening ports (#1375, at most every [`ports::MAX_AGE`]) of the running
/// ones. A terminal whose ports differ from the last list publishes `terminal.ports_changed`.
pub(crate) fn terminal_list(shared: &Shared, p: TerminalList) -> ApiResult {
    shared.expire_tokens();
    let mut events = Vec::new();
    let terminals: Vec<Terminal> = {
        let inner = lock(&shared.inner);
        let mut cache = lock(&shared.processes);
        let table = cache.table(Instant::now(), read_table);
        let running: Vec<(&str, u32)> = inner
            .terminals
            .iter()
            .filter(|t| t.info.status == TerminalStatus::Running)
            .filter_map(|t| Some((t.info.id.as_str(), t.host.as_ref()?.child_pid()?)))
            .collect();
        let mut seen = lock(&shared.ports);
        let roots: Vec<u32> = running.iter().map(|(_, pid)| *pid).collect();
        let ports = seen
            .ports(Instant::now(), || ports::read_ports(&roots))
            .cloned();
        // Every running terminal is checked, also those outside `space_id`, so a change is
        // published once whichever list sees it.
        for (id, pid) in &running {
            let now = ports.as_ref().and_then(|p| p.get(pid));
            if seen.changed(id, now.map(Vec::as_slice)) {
                events.push(Event::TerminalPortsChanged {
                    terminal_id: (*id).to_owned(),
                    listening_ports: now.cloned().unwrap_or_default(),
                });
            }
        }
        seen.retain(&running.iter().map(|(id, _)| *id).collect());
        inner
            .terminals
            .iter()
            .filter(|t| p.space_id.as_ref().is_none_or(|id| &t.info.space_id == id))
            .map(|t| {
                let mut info = t.info.clone();
                if info.status == TerminalStatus::Running {
                    let pid = t.host.as_ref().and_then(|h| h.child_pid());
                    info.memory_bytes = table
                        .zip(pid)
                        .and_then(|(table, pid)| tree_bytes(table, pid));
                    info.cpu_percent = table.zip(pid).and_then(|(table, pid)| tree_cpu(table, pid));
                    info.listening_ports = ports
                        .as_ref()
                        .zip(pid)
                        .and_then(|(ports, pid)| ports.get(&pid).cloned());
                }
                info
            })
            .collect()
    };
    for event in events {
        shared.publish(event);
    }
    Ok(serde_json::json!({ "terminals": terminals }))
}

/// Runs `ps` and parses it; `None` when it is missing or fails.
pub(crate) fn read_table() -> Option<Table> {
    if cfg!(windows) {
        return None;
    }
    let out = gui_path::command("ps")
        .args(["-A", "-o", "pid=,ppid=,rss=,%cpu="])
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| parse(&String::from_utf8_lossy(&out.stdout)))
}

/// Parses `pid ppid rss %cpu` lines (rss in kilobytes, `%cpu` with a point or a comma);
/// lines that do not fit are skipped.
pub(crate) fn parse(text: &str) -> Table {
    text.lines()
        .filter_map(|line| {
            let mut f = line.split_whitespace();
            let pid = f.next()?.parse::<u32>().ok()?;
            let ppid = f.next()?.parse::<u32>().ok()?;
            let rss_kb = f.next()?.parse::<u64>().ok()?;
            let cpu = f.next()?.replace(',', ".").parse::<f64>().ok()?;
            (cpu.is_finite() && cpu >= 0.0).then_some((pid, Proc { ppid, rss_kb, cpu }))
        })
        .collect()
}

/// The resident bytes of `root` and all its descendants; `None` when `root` is not in the table.
pub(crate) fn tree_bytes(table: &Table, root: u32) -> Option<u64> {
    let total: u64 = tree(table, root)?.iter().map(|pid| table[pid].rss_kb).sum();
    Some(total * 1024)
}

/// The CPU load of `root` and all its descendants in percent of one core, rounded; `None` when
/// `root` is not in the table.
pub(crate) fn tree_cpu(table: &Table, root: u32) -> Option<u32> {
    let total: f64 = tree(table, root)?.iter().map(|pid| table[pid].cpu).sum();
    // Saturating float-to-int cast; the sum is finite and not negative.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some(total.round() as u32)
}

/// `root` and all its descendants, `root` first; `None` when `root` is not in the table.
pub(crate) fn tree(table: &Table, root: u32) -> Option<Vec<u32>> {
    table.get(&root)?;
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for (pid, row) in table {
        children.entry(row.ppid).or_default().push(*pid);
    }
    let mut out = vec![root];
    let mut stack = vec![root];
    let mut seen = std::collections::HashSet::from([root]);
    while let Some(pid) = stack.pop() {
        for child in children.get(&pid).into_iter().flatten() {
            if seen.insert(*child) {
                out.push(*child);
                stack.push(*child);
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PS: &str = "    1     0  1000  0.0\n  10     1   200  1.5\n  11    10   300 40.2\n  12    11    50  0,4\n  20     1   999 99.0\nbad line\n  30     1   100\n";

    #[test]
    fn sums_the_child_and_its_descendants_only() {
        let t = parse(PS);
        assert_eq!(t.len(), 5);
        assert_eq!(tree_bytes(&t, 10), Some(550 * 1024));
        assert_eq!(tree_bytes(&t, 12), Some(50 * 1024));
        assert_eq!(tree_bytes(&t, 99), None);
    }

    #[test]
    fn sums_the_cpu_of_the_child_and_its_descendants_only() {
        let t = parse(PS);
        assert_eq!(t[&12].cpu, 0.4);
        assert_eq!(tree_cpu(&t, 10), Some(42));
        assert_eq!(tree_cpu(&t, 12), Some(0));
        assert_eq!(tree_cpu(&t, 20), Some(99));
        assert_eq!(tree_cpu(&t, 99), None);
    }

    #[test]
    fn a_row_without_a_valid_cpu_is_skipped() {
        let t = parse("1 0 10 abc\n2 0 10 -1.0\n3 0 10 NaN\n4 0 10 0.0\n");
        assert_eq!(t.keys().copied().collect::<Vec<_>>(), vec![4]);
    }

    #[test]
    fn a_cycle_is_counted_once() {
        let t = parse("1 2 10 1.0\n2 1 20 2.0\n");
        assert_eq!(tree_bytes(&t, 1), Some(30 * 1024));
        assert_eq!(tree_cpu(&t, 1), Some(3));
    }

    #[test]
    fn the_table_is_read_at_most_every_30_seconds() {
        let mut cache = Cache::default();
        let start = Instant::now();
        let mut reads = 0;
        for secs in [0, 10, 29, 31, 40] {
            let now = start + Duration::from_secs(secs);
            cache.table(now, || {
                reads += 1;
                Some(parse(PS))
            });
        }
        assert_eq!(reads, 2);
    }

    #[test]
    fn a_failed_read_is_cached_too() {
        let mut cache = Cache::default();
        let now = Instant::now();
        assert!(cache.table(now, || None).is_none());
        assert!(cache.table(now, || panic!("read again")).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn the_real_table_holds_this_process() {
        let table = read_table().expect("ps");
        assert!(tree_bytes(&table, std::process::id()).is_some_and(|b| b > 0));
        assert!(tree_cpu(&table, std::process::id()).is_some());
    }
}
