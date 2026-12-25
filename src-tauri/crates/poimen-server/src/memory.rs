//! Memory (#971) and CPU load (#1607) per terminal: the child of a PTY host and its
//! descendants.
//!
//! One `ps -A -o pid=,ppid=,rss=,time=` run (Linux procps, macOS) gives the process table; on Linux
//! the CPU time comes from `/proc/<pid>/stat`, which `ps` only gives in whole seconds. It is
//! kept for [`MAX_AGE`] and read again only by a request after that, never by a poll. On Linux the
//! memory is the sum of PSS (#1606) from `/proc/<pid>/smaps_rollup` of the tree's processes, read
//! once per table and kept with it; a process whose file cannot be read counts with its RSS.
//! Elsewhere it is the sum of RSS. Windows has no such command: the values stay absent there.
//! The CPU load is the CPU time a process used between two reads ([`CpuRecord`]).

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use poimen_core::bounded::output_within;
use poimen_core::gui_path;
use poimen_protocol::{Event, MemoryKind, Terminal, TerminalList, TerminalStatus};

use crate::device_allow::Role;
use crate::{ApiResult, Inner, Shared, lock, ports};

/// How old the process table may be before `terminal.list` reads it again.
pub(crate) const MAX_AGE: Duration = Duration::from_secs(30);

/// The shortest interval a load is computed over: a shorter one is mostly the granularity of the
/// CPU times. It is also the gap between the two reads of a request without a recent record.
pub(crate) const MIN_INTERVAL: Duration = Duration::from_millis(500);

/// One row of the process table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Proc {
    pub ppid: u32,
    /// Resident kilobytes.
    pub rss_kb: u64,
    /// CPU time the process has used since it started, in seconds.
    pub cpu_seconds: f64,
}

/// `pid` to its row.
pub(crate) type Table = HashMap<u32, Proc>;

/// The load of each process of a table read, percent of one core.
pub(crate) type Loads = HashMap<u32, f64>;

/// The CPU time of every process at one read.
struct Reading {
    at: Instant,
    seconds: HashMap<u32, f64>,
}

/// The one record of CPU times, updated by the full table reads of `terminal.list`,
/// `terminal.processes` and the history sampler. It keeps the last two readings, so that reads
/// closer than [`MIN_INTERVAL`] still have an older one to compare with.
#[derive(Default)]
pub(crate) struct CpuRecord {
    previous: Option<Reading>,
    last: Option<Reading>,
}

impl CpuRecord {
    /// The reading a read at `now` is compared with: the newest at least [`MIN_INTERVAL`] old.
    fn base(&self, now: Instant) -> Option<&Reading> {
        [&self.last, &self.previous]
            .into_iter()
            .flatten()
            .find(|r| now.saturating_duration_since(r.at) >= MIN_INTERVAL)
    }

    /// Whether the reading [`CpuRecord::loads`] would compare with at `now` is less than
    /// [`MAX_AGE`] old.
    pub fn is_recent(&self, now: Instant) -> bool {
        self.base(now)
            .is_some_and(|r| now.saturating_duration_since(r.at) < MAX_AGE)
    }

    /// The load of each `(pid, cpu_seconds)` of a read at `now`: the CPU time since the newest
    /// reading at least [`MIN_INTERVAL`] old, over the time since it. A pid missing from that
    /// reading (or one whose time went down: the pid was reused) counts with all its CPU time.
    /// `None` without such a reading. The read becomes the last one unless it follows the last
    /// one too closely.
    ///
    /// The caller holds the cache lock from before the read to this call, and `now` is when the
    /// read started: rows recorded after those of a later read would have CPU times below the
    /// base and count with their whole lifetime.
    pub fn loads(
        &mut self,
        now: Instant,
        cpu: impl IntoIterator<Item = (u32, f64)>,
    ) -> Option<Loads> {
        let seconds: HashMap<u32, f64> = cpu.into_iter().collect();
        let apart = |r: &Reading| now.saturating_duration_since(r.at) >= MIN_INTERVAL;
        let loads = self.base(now).map(|base| {
            let interval = now.saturating_duration_since(base.at).as_secs_f64();
            seconds
                .iter()
                .map(|(pid, &total)| {
                    let then = base.seconds.get(pid).copied().unwrap_or(0.0);
                    let used = if total < then { total } else { total - then };
                    (*pid, (used / interval * 100.0).min(max_load()))
                })
                .collect()
        });
        if self.last.as_ref().is_none_or(apart) {
            self.previous = self.last.replace(Reading { at: now, seconds });
        }
        loads
    }
}

/// The highest load there is: every logical core busy, in percent of one core.
pub(crate) fn max_load() -> f64 {
    static CORES: OnceLock<u32> = OnceLock::new();
    // `available_parallelism` follows the server's own affinity and quota, not the machine's.
    let cores = *CORES.get_or_init(|| {
        getconf("_NPROCESSORS_ONLN")
            .filter(|n| *n > 0)
            .unwrap_or_else(|| {
                std::thread::available_parallelism()
                    .map_or(1, |n| u32::try_from(n.get()).unwrap_or(u32::MAX))
            })
    });
    f64::from(cores) * 100.0
}

/// The process table and when it was read, with the PSS (kilobytes) of the processes a list
/// asked for since then (`None`: the process's PSS cannot be read).
#[derive(Default)]
pub(crate) struct Cache {
    read: Option<(Instant, Option<Table>)>,
    /// The loads of the current table; `None` before there is a reading to compare with.
    loads: Option<Loads>,
    /// The CPU times the loads are computed against, also those of the other table reads.
    pub cpu: CpuRecord,
    pss: HashMap<u32, Option<u64>>,
}

impl Cache {
    /// The table, read again when it is older than [`MAX_AGE`] at `now`. A failed read keeps the
    /// last table (`None` when there never was one) and counts as a read, so a missing or hanging
    /// `ps` is not retried at every list. A new table drops the PSS values of the old one and goes
    /// into [`Cache::cpu`].
    pub fn table(&mut self, now: Instant, read: impl FnOnce() -> Option<Table>) -> Option<&Table> {
        let fresh =
            matches!(&self.read, Some((at, _)) if now.saturating_duration_since(*at) < MAX_AGE);
        if !fresh {
            let table = match read() {
                Some(table) => {
                    self.pss.clear();
                    self.loads = self.cpu.loads(now, cpu_times(&table));
                    Some(table)
                }
                None => self.read.take().and_then(|(_, t)| t),
            };
            self.read = Some((now, table));
        }
        self.current()
    }

    /// The table last read, without reading it again.
    pub fn current(&self) -> Option<&Table> {
        self.read.as_ref().and_then(|(_, t)| t.as_ref())
    }

    /// The CPU load of `root` and its descendants in the current table; `None` without a table,
    /// a reading to compare it with or `root` in it.
    pub fn tree_cpu(&self, root: u32) -> Option<u32> {
        tree_cpu(self.current()?, self.loads.as_ref()?, root)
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

/// How long a `ps`, `lsof` or `getconf` run may take before it is killed and counts as failed.
pub(crate) const READ_LIMIT: Duration = Duration::from_secs(5);

/// What `terminal.list` reads the processes and ports with; tests replace it
/// ([`crate::Server::set_readers`]).
pub(crate) trait Readers: Send + Sync {
    fn table(&self) -> Option<Table> {
        read_table()
    }

    fn ports(&self, roots: &[u32]) -> Option<ports::Ports> {
        ports::read_ports(roots)
    }
}

/// `ps` and the listening sockets of this system.
pub(crate) struct SystemReaders;

impl Readers for SystemReaders {}

/// The id and child pid of each running terminal.
fn running(inner: &Inner) -> impl Iterator<Item = (&str, u32)> {
    inner
        .terminals
        .iter()
        .filter(|t| t.info.status == TerminalStatus::Running)
        .filter_map(|t| Some((t.info.id.as_str(), t.host.as_ref()?.child_pid()?)))
}

/// `terminal.list`: the terminals with the memory and the CPU load (the table is read at most every
/// [`MAX_AGE`]) and the listening ports (#1375, at most every [`ports::MAX_AGE`]) of the running
/// ones. A terminal whose ports differ from the last list publishes `terminal.ports_changed`.
///
/// `processes` is held over the whole list, so lists take turns; `inner` is free while `ps` and
/// `lsof` run.
///
/// A device gets no `verify`: its command and screen lines are terminal output (ADR 0037).
pub(crate) fn terminal_list(shared: &Shared, p: TerminalList, role: &Role) -> ApiResult {
    shared.expire_tokens();
    let readers = Arc::clone(&shared.readers.read().unwrap_or_else(|e| e.into_inner()));
    let mut events = Vec::new();
    let terminals: Vec<Terminal> = {
        // Before `inner`: another reader holds this lock while its `ps` runs.
        let mut cache = lock(&shared.processes);
        let roots: Vec<u32> = running(&lock(&shared.inner)).map(|(_, pid)| pid).collect();
        cache.table(Instant::now(), || readers.table());
        let mut seen = lock(&shared.ports);
        let ports = seen
            .ports(Instant::now(), || readers.ports(&roots))
            .cloned();
        let usage: HashMap<u32, _> = roots
            .iter()
            .map(|&pid| {
                let memory = cache.tree_memory(pid, read_pss);
                (pid, (memory, cache.tree_cpu(pid)))
            })
            .collect();
        let inner = lock(&shared.inner);
        // Every running terminal is checked, also those outside `space_id`, so a change is
        // published once whichever list sees it.
        for (id, pid) in running(&inner) {
            let now = ports.as_ref().and_then(|p| p.get(&pid));
            if seen.changed(id, now.map(Vec::as_slice)) {
                events.push(Event::TerminalPortsChanged {
                    terminal_id: id.to_owned(),
                    listening_ports: now.cloned().unwrap_or_default(),
                });
            }
        }
        seen.retain(&running(&inner).map(|(id, _)| id).collect());
        inner
            .terminals
            .iter()
            .filter(|t| p.space_id.as_ref().is_none_or(|id| &t.info.space_id == id))
            .map(|t| {
                let mut info = t.info.clone();
                if matches!(role, Role::Device { .. }) {
                    info.verify = None;
                }
                if info.status == TerminalStatus::Running {
                    let pid = t.host.as_ref().and_then(|h| h.child_pid());
                    let used = pid.and_then(|pid| usage.get(&pid));
                    let memory = used.and_then(|(memory, _)| *memory);
                    info.memory_bytes = memory.map(|(bytes, _)| bytes);
                    info.memory_kind = memory.map(|(_, kind)| kind);
                    info.cpu_percent = used.and_then(|(_, cpu)| *cpu);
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

/// Runs `ps` and parses it; `None` when it is missing, fails or takes longer than [`READ_LIMIT`].
pub(crate) fn read_table() -> Option<Table> {
    if cfg!(windows) {
        return None;
    }
    let mut cmd = gui_path::command("ps");
    cmd.args(["-A", "-o", "pid=,ppid=,rss=,time="]);
    let (status, out) = output_within(cmd, READ_LIMIT)?;
    status.success().then(|| {
        let mut table = parse(&String::from_utf8_lossy(&out));
        for (pid, row) in &mut table {
            row.cpu_seconds = read_cpu_seconds(*pid).unwrap_or(row.cpu_seconds);
        }
        table
    })
}

/// The `(pid, cpu_seconds)` of a table.
fn cpu_times(table: &Table) -> impl Iterator<Item = (u32, f64)> {
    table.iter().map(|(pid, row)| (*pid, row.cpu_seconds))
}

/// The CPU time of `pid` from `/proc` on Linux; `None` elsewhere and where it cannot be read.
pub(crate) fn read_cpu_seconds(pid: u32) -> Option<f64> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    cpu_seconds_in(Path::new("/proc"), pid, clock_ticks())
}

/// `utime + stime` of `<proc>/<pid>/stat` in seconds. The fields are counted behind the command
/// name, which may hold spaces and parentheses.
pub(crate) fn cpu_seconds_in(proc: &Path, pid: u32, ticks: f64) -> Option<f64> {
    let text = std::fs::read_to_string(proc.join(pid.to_string()).join("stat")).ok()?;
    let mut f = text.rsplit_once(')')?.1.split_whitespace().skip(11);
    let utime: u32 = f.next()?.parse().ok()?;
    let stime: u32 = f.next()?.parse().ok()?;
    Some((f64::from(utime) + f64::from(stime)) / ticks)
}

/// The clock ticks per second of `/proc` (`getconf CLK_TCK`), asked once; 100 where that fails.
fn clock_ticks() -> f64 {
    static TICKS: OnceLock<f64> = OnceLock::new();
    *TICKS.get_or_init(|| {
        getconf("CLK_TCK")
            .filter(|t| *t > 0)
            .map_or(100.0, f64::from)
    })
}

/// The number `getconf <name>` prints; `None` on Windows and where it fails.
fn getconf(name: &str) -> Option<u32> {
    if cfg!(windows) {
        return None;
    }
    let mut cmd = gui_path::command("getconf");
    cmd.arg(name);
    let (_, out) = output_within(cmd, READ_LIMIT)?;
    String::from_utf8_lossy(&out).trim().parse().ok()
}

/// The `time` of `ps`, `[[dd-]hh:]mm:ss[.cc]` (macOS gives hundredths, minutes past 59), in
/// seconds.
pub(crate) fn parse_time(text: &str) -> Option<f64> {
    let (days, clock) = match text.split_once('-') {
        Some((days, clock)) => (days.parse::<u32>().ok()?, clock),
        None => (0, text),
    };
    let clock = clock.split(':').try_fold(0.0, |total, part| {
        let value = part.replace(',', ".").parse::<f64>().ok()?;
        (value.is_finite() && value >= 0.0).then_some(total * 60.0 + value)
    })?;
    Some(f64::from(days) * 86_400.0 + clock)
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

/// Parses `pid ppid rss time` lines (rss in kilobytes, `time` as [`parse_time`] reads it);
/// lines that do not fit are skipped.
pub(crate) fn parse(text: &str) -> Table {
    text.lines()
        .filter_map(|line| {
            let mut f = line.split_whitespace();
            let pid = f.next()?.parse::<u32>().ok()?;
            let ppid = f.next()?.parse::<u32>().ok()?;
            let rss_kb = f.next()?.parse::<u64>().ok()?;
            let cpu_seconds = parse_time(f.next()?)?;
            let row = Proc {
                ppid,
                rss_kb,
                cpu_seconds,
            };
            Some((pid, row))
        })
        .collect()
}

/// The CPU load of `root` and all its descendants in percent of one core, rounded and at most
/// [`max_load`]; `None` when `root` is not in the table.
pub(crate) fn tree_cpu(table: &Table, loads: &Loads, root: u32) -> Option<u32> {
    let total: f64 = tree(table, root)?
        .iter()
        .filter_map(|pid| loads.get(pid))
        .sum();
    let total = total.min(max_load());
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
#[path = "memory_tests.rs"]
mod server_tests;

#[cfg(test)]
mod tests {
    use super::*;

    const PS: &str = "    1     0  1000  0:00\n  10     1   200  0:01.50\n  11    10   300 1:40.20\n  12    11    50  0:00,40\n  20     1   999 99:00.00\nbad line\n  30     1   100\n";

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

    /// The loads of two reads of `(pid, cpu_seconds)`, `secs` apart.
    fn loads(then: &[(u32, f64)], now: &[(u32, f64)], secs: u64) -> Loads {
        let mut record = CpuRecord::default();
        let start = Instant::now();
        assert!(record.loads(start, then.iter().copied()).is_none());
        let later = start + Duration::from_secs(secs);
        record.loads(later, now.iter().copied()).unwrap()
    }

    #[test]
    fn a_new_process_counts_its_cpu_time_over_the_interval() {
        // It has just started: a lifetime `%cpu` would be far above 100.
        let l = loads(&[(1, 0.0)], &[(1, 0.0), (2, 0.1)], 30);
        assert!((l[&2] - 1.0 / 3.0).abs() < 1e-9, "{l:?}");
    }

    #[test]
    fn the_load_is_the_cpu_time_between_the_reads() {
        let l = loads(&[(1, 100.0), (2, 50.0)], &[(1, 105.0), (2, 0.5)], 10);
        assert!((l[&1] - 50.0).abs() < 1e-9, "{l:?}");
        assert!((l[&2] - 5.0).abs() < 1e-9, "a reused pid: {l:?}");
    }

    #[test]
    fn reads_too_close_together_compare_with_an_older_one() {
        let mut record = CpuRecord::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        record.loads(at(0), [(1, 0.0)]);
        assert!(record.loads(at(1), [(1, 0.01)]).is_none());
        let second = record.loads(at(1_000), [(1, 0.5)]).unwrap();
        assert!((second[&1] - 50.0).abs() < 1e-9, "{second:?}");
        // 1 ms later: still against the first reading, not the one just taken.
        let third = record.loads(at(1_001), [(1, 0.5)]).unwrap();
        assert!((third[&1] - 0.5 / 1.001 * 100.0).abs() < 1e-9, "{third:?}");
    }

    #[test]
    fn sums_the_cpu_of_the_child_and_its_descendants_only() {
        let t = parse(PS);
        assert!((t[&12].cpu_seconds - 0.4).abs() < 1e-9);
        let l = Loads::from([(10, 1.5), (11, 40.2), (12, 0.4), (20, 99.0)]);
        assert_eq!(tree_cpu(&t, &l, 10), Some(42));
        assert_eq!(tree_cpu(&t, &l, 12), Some(0));
        assert_eq!(tree_cpu(&t, &l, 20), Some(99));
        assert_eq!(tree_cpu(&t, &l, 99), None);
    }

    #[test]
    fn a_tree_of_new_short_processes_reads_their_cpu_time_only() {
        let ps: String = (2..22).map(|pid| format!("{pid} 1 10 0:00.50\n")).collect();
        let t = parse(&format!("1 0 10 0:00\n{ps}"));
        let now: Vec<(u32, f64)> = cpu_times(&t).collect();
        let l = loads(&[(1, 0.0)], &now, 30);
        // 10 s of CPU in 30 s.
        let got = tree_cpu(&t, &l, 1).unwrap();
        assert_eq!(got, 33);
        assert!(f64::from(got) <= max_load());
    }

    #[test]
    fn a_tree_is_clamped_to_all_cores() {
        let t = parse("1 0 10 0:00\n2 1 10 0:00\n");
        let l = Loads::from([(1, max_load()), (2, max_load())]);
        let got = tree_cpu(&t, &l, 1).unwrap();
        assert!((f64::from(got) - max_load()).abs() < 1e-9, "{got}");
    }

    #[test]
    fn the_first_table_has_no_cpu_value() {
        let mut c = Cache::default();
        let start = Instant::now();
        c.table(start, || Some(parse(PS)));
        assert_eq!(c.tree_cpu(10), None);
        c.table(start + MAX_AGE, || Some(parse(PS)));
        assert_eq!(c.tree_cpu(10), Some(0));
    }

    #[test]
    fn parses_the_time_of_ps() {
        let near = |text, want: f64| (parse_time(text).unwrap() - want).abs() < 1e-9;
        assert!(near("0:01.50", 1.5));
        assert!(near("123:45.67", 123.0 * 60.0 + 45.67));
        assert!(near("1-02:03:04", 93_784.0));
        for bad in ["abc", "-1.0", "NaN"] {
            assert_eq!(parse_time(bad), None, "{bad}");
        }
    }

    #[test]
    fn reads_the_cpu_time_of_stat_behind_the_command_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("7")).unwrap();
        let stat = "7 (a) b) S 1 7 7 0 -1 0 0 0 0 0 150 50 0 0 20 0 1 0 100\n";
        std::fs::write(dir.path().join("7/stat"), stat).unwrap();
        let got = cpu_seconds_in(dir.path(), 7, 100.0).unwrap();
        assert!((got - 2.0).abs() < 1e-9, "{got}");
        assert_eq!(cpu_seconds_in(dir.path(), 8, 100.0), None);
    }

    #[test]
    fn a_row_without_a_valid_cpu_time_is_skipped() {
        let t = parse("1 0 10 abc\n2 0 10 -1.0\n3 0 10 NaN\n4 0 10 0:00\n");
        assert_eq!(t.keys().copied().collect::<Vec<_>>(), vec![4]);
    }

    #[test]
    fn a_cycle_is_counted_once() {
        let mut c = cache("1 2 10 0:00\n2 1 20 0:00\n");
        assert_eq!(c.tree_memory(1, NO_PSS), Some((30 * 1024, MemoryKind::Rss)));
        let l = Loads::from([(1, 1.0), (2, 2.0)]);
        assert_eq!(tree_cpu(c.current().unwrap(), &l, 1), Some(3));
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
            let now = start + Duration::from_secs(secs);
            c.table(now, || Some(parse(PS)));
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

    #[test]
    fn a_failed_read_keeps_the_last_table() {
        let mut cache = cache(PS);
        let later = Instant::now() + MAX_AGE;
        cache.table(later, || None);
        assert_eq!(
            cache.tree_memory(12, NO_PSS),
            Some((50 * 1024, MemoryKind::Rss))
        );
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
        if cfg!(target_os = "linux") {
            assert!(read_cpu_seconds(std::process::id()).is_some());
        }
    }
}
