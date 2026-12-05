//! Memory (#971) and CPU load (#1607) per terminal: the child of a PTY host and its
//! descendants.
//!
//! One `ps -A -o pid=,ppid=,rss=,%cpu=` run (Linux procps, macOS) gives the process table; it is
//! kept for [`MAX_AGE`] and read again only by a request after that, never by a poll. On Linux the
//! memory is the sum of PSS (#1606) from `/proc/<pid>/smaps_rollup` of the tree's processes, read
//! once per table and kept with it; a process whose file cannot be read counts with its RSS.
//! Elsewhere it is the sum of RSS. Windows has no such command: the values stay absent there.

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use poimen_core::gui_path;
use poimen_protocol::{Event, MemoryKind, Terminal, TerminalList, TerminalStatus};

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

/// The process table and when it was read, with the PSS (kilobytes) of the processes a list
/// asked for since then (`None`: the process's PSS cannot be read).
#[derive(Default)]
pub(crate) struct Cache {
    read: Option<(Instant, Option<Table>)>,
    pss: HashMap<u32, Option<u64>>,
}

impl Cache {
    /// The table, read again when it is older than [`MAX_AGE`] at `now`. `None` where it cannot
    /// be read; that answer is cached as well, so a missing `ps` is not retried at every list.
    /// A new table drops the PSS values of the old one.
    pub fn table(&mut self, now: Instant, read: impl FnOnce() -> Option<Table>) -> Option<&Table> {
        let fresh =
            matches!(&self.read, Some((at, _)) if now.saturating_duration_since(*at) < MAX_AGE);
        if !fresh {
            self.read = Some((now, read()));
            self.pss.clear();
        }
        self.current()
    }

    /// The table last read, without reading it again.
    pub fn current(&self) -> Option<&Table> {
        self.read.as_ref().and_then(|(_, t)| t.as_ref())
    }

    /// The memory of `root` and its descendants in the current table: the sum of PSS, `pss`
    /// asked once per process and table, with the RSS of a process `pss` has no value for.
    /// [`MemoryKind::Pss`] when at least one process gave its PSS, else [`MemoryKind::Rss`].
    /// `None` without a table or when `root` is not in it.
    pub fn tree_memory(
        &mut self,
        root: u32,
        mut pss: impl FnMut(u32) -> Option<u64>,
    ) -> Option<(u64, MemoryKind)> {
        let table = self.read.as_ref()?.1.as_ref()?;
        let (mut kb, mut any_pss) = (0, false);
        for pid in tree(table, root)? {
            let value = *self.pss.entry(pid).or_insert_with(|| pss(pid));
            any_pss |= value.is_some();
            kb += value.unwrap_or(table[&pid].rss_kb);
        }
        let kind = if any_pss {
            MemoryKind::Pss
        } else {
            MemoryKind::Rss
        };
        Some((kb * 1024, kind))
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
        cache.table(Instant::now(), read_table);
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
                    let memory = pid.and_then(|pid| cache.tree_memory(pid, read_pss));
                    info.memory_bytes = memory.map(|(bytes, _)| bytes);
                    info.memory_kind = memory.map(|(_, kind)| kind);
                    info.cpu_percent = cache
                        .current()
                        .zip(pid)
                        .and_then(|(t, pid)| tree_cpu(t, pid));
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

/// The PSS of `pid` in kilobytes on Linux; `None` elsewhere and where it cannot be read.
pub(crate) fn read_pss(pid: u32) -> Option<u64> {
    if cfg!(target_os = "linux") {
        pss_in(Path::new("/proc"), pid)
    } else {
        None
    }
}

/// The `Pss:` line of `<proc>/<pid>/smaps_rollup` in kilobytes; `None` when the file cannot be
/// read (the process is gone or belongs to another user) or has no such line.
pub(crate) fn pss_in(proc: &Path, pid: u32) -> Option<u64> {
    let text = std::fs::read_to_string(proc.join(pid.to_string()).join("smaps_rollup")).ok()?;
    text.lines().find_map(|line| {
        let mut f = line.split_whitespace();
        (f.next()? == "Pss:").then_some(())?;
        f.next()?.parse().ok()
    })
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

    /// A cache holding the table of `ps`.
    fn cache(ps: &str) -> Cache {
        let mut cache = Cache::default();
        cache.table(Instant::now(), || Some(parse(ps)));
        cache
    }

    const NO_PSS: fn(u32) -> Option<u64> = |_| None;

    #[test]
    fn sums_the_child_and_its_descendants_only() {
        assert_eq!(parse(PS).len(), 5);
        let mut c = cache(PS);
        assert_eq!(
            c.tree_memory(10, NO_PSS),
            Some((550 * 1024, MemoryKind::Rss))
        );
        assert_eq!(
            c.tree_memory(12, NO_PSS),
            Some((50 * 1024, MemoryKind::Rss))
        );
        assert_eq!(c.tree_memory(99, NO_PSS), None);
        assert_eq!(Cache::default().tree_memory(10, NO_PSS), None);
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
        let mut c = cache("1 2 10 1.0\n2 1 20 2.0\n");
        assert_eq!(c.tree_memory(1, NO_PSS), Some((30 * 1024, MemoryKind::Rss)));
        assert_eq!(tree_cpu(c.current().unwrap(), 1), Some(3));
    }

    /// A fake `/proc` with a `smaps_rollup` for each `(pid, pss kilobytes)`.
    fn fake_proc(entries: &[(u32, u64)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (pid, pss) in entries {
            let d = dir.path().join(pid.to_string());
            std::fs::create_dir(&d).unwrap();
            let text = format!(
                "55d0c0000000-7ffc00000000 ---p 00000000 00:00 0  [rollup]\nRss:  {} kB\nPss:  {pss} kB\nPss_Anon:  1 kB\nPss_File:  2 kB\n",
                pss * 2
            );
            std::fs::write(d.join("smaps_rollup"), text).unwrap();
        }
        dir
    }

    #[test]
    fn reads_the_pss_line_of_smaps_rollup() {
        let proc = fake_proc(&[(10, 120)]);
        assert_eq!(pss_in(proc.path(), 10), Some(120));
        assert_eq!(pss_in(proc.path(), 11), None);
        std::fs::write(proc.path().join("10/smaps_rollup"), "Rss: 5 kB\n").unwrap();
        assert_eq!(pss_in(proc.path(), 10), None);
    }

    #[test]
    fn sums_pss_over_the_tree_and_the_rss_of_an_unreadable_process() {
        // 10 and 12 have a smaps_rollup, 11 has none (another user's): its RSS of 300 counts.
        let proc = fake_proc(&[(10, 120), (12, 20), (20, 7)]);
        let mut c = cache(PS);
        let got = c.tree_memory(10, |pid| pss_in(proc.path(), pid));
        assert_eq!(got, Some(((120 + 300 + 20) * 1024, MemoryKind::Pss)));
    }

    #[test]
    fn pss_is_read_once_per_table() {
        let start = Instant::now();
        let mut c = Cache::default();
        let mut reads = 0;
        for secs in [0, 10, 31] {
            c.table(start + Duration::from_secs(secs), || Some(parse(PS)));
            c.tree_memory(12, |_| {
                reads += 1;
                Some(1)
            });
        }
        assert_eq!(reads, 2);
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
        let mut cache = Cache::default();
        cache.table(Instant::now(), read_table).expect("ps");
        let (bytes, kind) = cache.tree_memory(std::process::id(), read_pss).unwrap();
        assert!(bytes > 0);
        let want = if cfg!(target_os = "linux") {
            MemoryKind::Pss
        } else {
            MemoryKind::Rss
        };
        assert_eq!(kind, want);
        assert!(tree_cpu(cache.current().unwrap(), std::process::id()).is_some());
    }
}
