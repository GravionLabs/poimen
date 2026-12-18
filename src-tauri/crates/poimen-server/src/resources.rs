//! The short history and the last peaks of a terminal's memory and CPU load (#1609).
//!
//! A background sampler reads one `ps` table every [`INTERVAL`] while at least one running
//! terminal has a child process (the process its PTY host started) and records, per terminal, a
//! [`ResourceSample`] of the tree into a ring of [`CAPACITY`] samples and the sample with the
//! highest memory and the one with the highest CPU load, each with its three largest processes.
//! The thread is started when a terminal is spawned (and by the hibernation sweep, for adopted
//! and revived terminals) and ends as soon as no terminal has a child process: nothing is sampled
//! for idle terminals. The history lives in memory only; `terminal.resources` reads it.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Weak};
use std::thread;
use std::time::Duration;

use poimen_protocol::{
    MemoryKind, ResourcePeak, ResourceSample, TerminalProcess, TerminalResources,
    TerminalResourcesResult, TerminalStatus,
};

use crate::memory::{Loads, max_load};
use crate::processes::{Row, list, pss_bytes, read_loads};
use crate::{ApiResult, Inner, Shared, lock, not_found, now_millis};

/// How often the sampler reads the process table.
pub(crate) const INTERVAL: Duration = Duration::from_secs(10);
/// Samples kept per terminal: ten minutes at [`INTERVAL`].
pub(crate) const CAPACITY: usize = 60;
/// Processes kept with a peak.
const TOP: usize = 3;

/// The samples and peaks of one terminal.
#[derive(Debug, Default)]
pub(crate) struct History {
    samples: VecDeque<ResourceSample>,
    memory_peak: Option<ResourcePeak>,
    cpu_peak: Option<ResourcePeak>,
}

impl History {
    /// Records the tree `processes` (as `terminal.processes` lists it) at `at_ms`. A peak is
    /// replaced by a sample at least as high, so it is the last one at that height.
    pub fn record(&mut self, at_ms: u64, processes: &[TerminalProcess]) {
        if processes.is_empty() {
            return;
        }
        let sample = ResourceSample {
            at_ms,
            memory_bytes: processes.iter().map(|p| p.memory_bytes).sum(),
            memory_kind: if processes.iter().any(|p| p.memory_kind == MemoryKind::Pss) {
                MemoryKind::Pss
            } else {
                MemoryKind::Rss
            },
            cpu_percent: processes
                .iter()
                .map(|p| p.cpu_percent)
                .sum::<f64>()
                .min(max_load()),
        };
        if self
            .memory_peak
            .as_ref()
            .is_none_or(|p| sample.memory_bytes >= p.sample.memory_bytes)
        {
            let top = largest(processes, |a, b| b.memory_bytes.cmp(&a.memory_bytes));
            self.memory_peak = Some(peak(&sample, top));
        }
        if self
            .cpu_peak
            .as_ref()
            .is_none_or(|p| sample.cpu_percent >= p.sample.cpu_percent)
        {
            let top = largest(processes, |a, b| b.cpu_percent.total_cmp(&a.cpu_percent));
            self.cpu_peak = Some(peak(&sample, top));
        }
        if self.samples.len() == CAPACITY {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    /// The answer of `terminal.resources`.
    pub fn result(&self) -> TerminalResourcesResult {
        TerminalResourcesResult {
            samples: self.samples.iter().cloned().collect(),
            memory_peak: self.memory_peak.clone(),
            cpu_peak: self.cpu_peak.clone(),
            ..empty_result()
        }
    }
}

fn peak(sample: &ResourceSample, processes: Vec<TerminalProcess>) -> ResourcePeak {
    ResourcePeak {
        sample: sample.clone(),
        processes,
    }
}

/// The [`TOP`] first of `processes` in the order of `cmp`.
fn largest(
    processes: &[TerminalProcess],
    cmp: impl Fn(&TerminalProcess, &TerminalProcess) -> std::cmp::Ordering,
) -> Vec<TerminalProcess> {
    let mut sorted = processes.to_vec();
    sorted.sort_by(cmp);
    sorted.truncate(TOP);
    sorted
}

fn empty_result() -> TerminalResourcesResult {
    TerminalResourcesResult {
        interval_ms: u64::try_from(INTERVAL.as_millis()).unwrap_or(u64::MAX),
        capacity: u32::try_from(CAPACITY).unwrap_or(u32::MAX),
        ..Default::default()
    }
}

/// The sampler's state: whether its thread runs and the history per terminal.
#[derive(Debug, Default)]
pub(crate) struct Sampler {
    running: bool,
    terminals: HashMap<String, History>,
}

impl Sampler {
    /// Marks the sampler running; `true` when it was not, so the caller starts the thread.
    pub fn claim(&mut self) -> bool {
        !std::mem::replace(&mut self.running, true)
    }

    /// The thread's check before each sample: drops the history of terminals that are gone
    /// (not in `known`) and stops the sampler (`false`) when no terminal has a child process.
    pub fn keep_running(&mut self, roots: &[(String, u32)], known: &HashSet<&str>) -> bool {
        self.terminals.retain(|id, _| known.contains(id.as_str()));
        self.running = !roots.is_empty();
        self.running
    }

    /// Whether the thread runs.
    pub fn running(&self) -> bool {
        self.running
    }

    /// One sample of every root's tree in `rows` at `at_ms`, the memory from `pss` where it
    /// gives a value. A root missing from `rows` (its child just ended) records nothing.
    pub fn record(
        &mut self,
        at_ms: u64,
        roots: &[(String, u32)],
        rows: &HashMap<u32, Row>,
        loads: &Loads,
        pss: impl Fn(u32) -> Option<u64>,
    ) {
        for (id, pid) in roots {
            let processes = list(rows, loads, *pid, &pss);
            if !processes.is_empty() {
                self.terminals
                    .entry(id.clone())
                    .or_default()
                    .record(at_ms, &processes);
            }
        }
    }

    /// The history of `terminal_id`; empty when it has none.
    pub fn result(&self, terminal_id: &str) -> TerminalResourcesResult {
        self.terminals
            .get(terminal_id)
            .map_or_else(empty_result, History::result)
    }
}

/// The running terminals with a child process: their id and the child's pid.
pub(crate) fn roots(inner: &Inner) -> Vec<(String, u32)> {
    inner
        .terminals
        .iter()
        .filter(|t| t.info.status == TerminalStatus::Running)
        .filter_map(|t| Some((t.info.id.clone(), t.host.as_ref()?.child_pid()?)))
        .collect()
}

/// Starts the sampler thread unless it runs; the thread itself ends at once when no terminal has
/// a child process. Called with or without the `inner` lock (taken before `resources`).
pub(crate) fn start(shared: &Arc<Shared>) {
    if lock(&shared.resources).claim() {
        let weak = Arc::downgrade(shared);
        thread::spawn(move || run(&weak));
    }
}

/// Starts the sampler when a terminal has a child process and it does not run (the hibernation
/// sweep calls it, so adopted and revived terminals are sampled too).
pub(crate) fn ensure(shared: &Arc<Shared>) {
    let inner = lock(&shared.inner);
    if !lock(&shared.resources).running() && !roots(&inner).is_empty() {
        start(shared);
    }
}

fn run(shared: &Weak<Shared>) {
    loop {
        let Some(shared) = shared.upgrade() else {
            return;
        };
        let roots = {
            let inner = lock(&shared.inner);
            let roots = roots(&inner);
            let known: HashSet<&str> = inner.terminals.iter().map(|t| t.info.id.as_str()).collect();
            if !lock(&shared.resources).keep_running(&roots, &known) {
                return;
            }
            roots
        };
        // The table is read without a lock: `ps` may take a moment.
        if let Some((rows, loads)) = read_loads(&shared.processes) {
            lock(&shared.resources).record(now_millis(), &roots, &rows, &loads, pss_bytes);
        }
        drop(shared);
        // A park, not a sleep: an early wake only samples sooner.
        thread::park_timeout(INTERVAL);
    }
}

/// `terminal.resources`: the history and peaks of a terminal; `not_found` for an unknown one.
pub(crate) fn terminal_resources(shared: &Shared, p: TerminalResources) -> ApiResult {
    let inner = lock(&shared.inner);
    if !inner.terminals.iter().any(|t| t.info.id == p.terminal_id) {
        return Err(not_found("terminal", &p.terminal_id));
    }
    let result = lock(&shared.resources).result(&p.terminal_id);
    Ok(serde_json::to_value(result).unwrap_or_default())
}

#[cfg(test)]
#[path = "resources_tests.rs"]
mod tests;
