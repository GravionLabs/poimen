//! `terminal.processes` (#1608): the processes of a terminal's tree with pid, parent, command,
//! memory and CPU load. One `ps -A -o pid=,ppid=,rss=,time=,comm=` run per request, no cache and no
//! background work (two runs, [`MIN_INTERVAL`] apart, without a recent CPU record). On Linux the
//! CPU time comes from `/proc/<pid>/stat`; on Linux the memory is the PSS of `/proc/<pid>/smaps_rollup` where it can be
//! read, else the RSS of `ps`. Windows has no such command: the list stays empty there.

use std::collections::HashMap;
use std::sync::Mutex;
use std::thread;
use std::time::Instant;

use poimen_core::bounded::output_within;
use poimen_core::gui_path;
use poimen_protocol::{MemoryKind, TerminalProcess, TerminalProcesses, TerminalStatus};

use crate::memory::{
    Cache, Loads, MIN_INTERVAL, Proc, READ_LIMIT, Table, parse_time, read_cpu_seconds, tree,
};
use crate::{ApiResult, Shared, lock, not_found};

/// One row of the `ps` table with its command name.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Row {
    pub proc: Proc,
    pub command: String,
}

/// `terminal.processes`: `not_found` for an unknown terminal, an empty list for an exited one.
pub(crate) fn terminal_processes(shared: &Shared, p: TerminalProcesses) -> ApiResult {
    let pid = {
        let inner = lock(&shared.inner);
        let entry = inner
            .terminals
            .iter()
            .find(|t| t.info.id == p.terminal_id)
            .ok_or_else(|| not_found("terminal", &p.terminal_id))?;
        (entry.info.status == TerminalStatus::Running)
            .then(|| entry.host.as_ref().and_then(|h| h.child_pid()))
            .flatten()
    };
    // The table is read without the lock: `ps` may take a moment.
    let processes = pid
        .and_then(|pid| {
            let (rows, loads) = read_loads(&shared.processes)?;
            Some(list(&rows, &loads, pid, pss_bytes))
        })
        .unwrap_or_default();
    Ok(serde_json::json!({ "processes": processes }))
}

/// The table and the load of each process, computed with the shared record of
/// `cache`.
pub(crate) fn read_loads(cache: &Mutex<Cache>) -> Option<(HashMap<u32, Row>, Loads)> {
    measure(cache, Instant::now, read_rows, || {
        // A park may wake early, and the two reads need the whole interval between them.
        let end = Instant::now() + MIN_INTERVAL;
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            thread::park_timeout(left);
        }
    })
}

/// [`read_loads`] with its clock, table and pause: a second read after `wait` when the record is
/// missing or older than [`crate::memory::MAX_AGE`], or gives no loads yet. The cache is locked
/// over each read and its record, not over the pause.
pub(crate) fn measure(
    cache: &Mutex<Cache>,
    now: impl Fn() -> Instant,
    mut read: impl FnMut() -> Option<HashMap<u32, Row>>,
    wait: impl FnOnce(),
) -> Option<(HashMap<u32, Row>, Loads)> {
    // The rows, their loads and whether those are against a recent reading.
    let mut take = || {
        let mut cache = lock(cache);
        let at = now();
        let recent = cache.cpu.is_recent(at);
        let rows = read()?;
        let cpu = rows.iter().map(|(pid, row)| (*pid, row.proc.cpu_seconds));
        let loads = cache.cpu.loads(at, cpu);
        Some((rows, loads, recent))
    };
    let (rows, loads, recent) = take()?;
    if let Some(loads) = loads.filter(|_| recent) {
        return Some((rows, loads));
    }
    wait();
    let (rows, loads, _) = take()?;
    Some((rows, loads.unwrap_or_default()))
}

/// The processes of `root`'s tree, `root` first; the memory from `pss` where it gives a value,
/// else the RSS of the row, and the CPU load from `loads`. Empty when `root` is not in `rows`.
pub(crate) fn list(
    rows: &HashMap<u32, Row>,
    loads: &Loads,
    root: u32,
    pss: impl Fn(u32) -> Option<u64>,
) -> Vec<TerminalProcess> {
    let table: Table = rows.iter().map(|(pid, row)| (*pid, row.proc)).collect();
    tree(&table, root)
        .unwrap_or_default()
        .into_iter()
        .map(|pid| {
            let row = &rows[&pid];
            let (memory_bytes, memory_kind) = match pss(pid) {
                Some(bytes) => (bytes, MemoryKind::Pss),
                None => (row.proc.rss_kb * 1024, MemoryKind::Rss),
            };
            TerminalProcess {
                pid,
                ppid: row.proc.ppid,
                command: row.command.clone(),
                memory_bytes,
                memory_kind,
                cpu_percent: loads.get(&pid).copied().unwrap_or(0.0),
            }
        })
        .collect()
}

/// The rows of [`ps_rows`] with the CPU time of `/proc` where there is one.
pub(crate) fn read_rows() -> Option<HashMap<u32, Row>> {
    let mut rows = ps_rows()?;
    for (pid, row) in &mut rows {
        row.proc.cpu_seconds = read_cpu_seconds(*pid).unwrap_or(row.proc.cpu_seconds);
    }
    Some(rows)
}

/// Runs `ps` and parses it; `None` when it is missing, fails or takes longer than
/// [`READ_LIMIT`]. For callers without a use for the CPU time.
pub(crate) fn ps_rows() -> Option<HashMap<u32, Row>> {
    if cfg!(windows) {
        return None;
    }
    let mut cmd = gui_path::command("ps");
    cmd.args(["-A", "-o", "pid=,ppid=,rss=,time=,comm="]);
    let (status, out) = output_within(cmd, READ_LIMIT)?;
    status
        .success()
        .then(|| parse(&String::from_utf8_lossy(&out)))
}

/// Parses `pid ppid rss time comm` lines as [`crate::memory::parse`] does, the command being the
/// rest of the line (it may hold spaces); a path (macOS gives one) becomes its file name. Lines
/// that do not fit are skipped.
pub(crate) fn parse(text: &str) -> HashMap<u32, Row> {
    text.lines()
        .filter_map(|line| {
            let (fields, command) = split_fields::<4>(line)?;
            let [pid, ppid, rss, cpu] = fields;
            let pid = pid.parse::<u32>().ok()?;
            let ppid = ppid.parse::<u32>().ok()?;
            let rss_kb = rss.parse::<u64>().ok()?;
            let cpu_seconds = parse_time(cpu)?;
            let command = if command.starts_with('/') {
                command.rsplit('/').next().unwrap_or(command)
            } else {
                command
            };
            (!command.is_empty()).then(|| {
                let proc = Proc {
                    ppid,
                    rss_kb,
                    cpu_seconds,
                };
                let command = command.to_owned();
                (pid, Row { proc, command })
            })
        })
        .collect()
}

/// The first `N` whitespace-separated fields of `line` and the trimmed rest.
fn split_fields<const N: usize>(line: &str) -> Option<([&str; N], &str)> {
    let mut rest = line.trim_start();
    let mut fields = [""; N];
    for field in &mut fields {
        let end = rest.find(char::is_whitespace)?;
        *field = &rest[..end];
        rest = rest[end..].trim_start();
    }
    Some((fields, rest.trim_end()))
}

/// The PSS of `pid` in bytes from `/proc/<pid>/smaps_rollup`; `None` off Linux and where the file
/// cannot be read (another user's process, an ended one, a kernel without it).
pub(crate) fn pss_bytes(pid: u32) -> Option<u64> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    parse_pss(&std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).ok()?)
}

/// The `Pss:` line of an `smaps_rollup` text in bytes.
pub(crate) fn parse_pss(text: &str) -> Option<u64> {
    let line = text.lines().find_map(|l| l.strip_prefix("Pss:"))?;
    let kb = line.trim().strip_suffix("kB")?.trim().parse::<u64>().ok()?;
    Some(kb * 1024)
}

#[cfg(test)]
#[path = "processes_tests.rs"]
mod tests;
