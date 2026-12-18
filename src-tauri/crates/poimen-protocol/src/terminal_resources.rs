//! `terminal.resources` (#1609): the short history of a terminal's memory and CPU load and its
//! last peaks, sampled in the background by the server while the terminal has a child process.
//! Kept in memory only: a server restart starts empty. A server that predates it answers
//! `unknown_method`.

use serde::{Deserialize, Serialize};

use crate::{MemoryKind, TerminalProcess};

/// `terminal.resources`: the history and peaks of `terminal_id`. Answers
/// [`TerminalResourcesResult`]; `not_found` for an unknown terminal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalResources {
    pub terminal_id: String,
}

/// One sample of a terminal's tree: the host's child and all its descendants.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResourceSample {
    /// When the sample was taken, milliseconds since the Unix epoch.
    pub at_ms: u64,
    pub memory_bytes: u64,
    pub memory_kind: MemoryKind,
    /// The load of the tree between two reads of the process table, percent of one core, at most
    /// the logical cores times 100.
    pub cpu_percent: f64,
}

/// The sample with the highest memory (or CPU load) seen, with the largest processes of the tree
/// at that moment (at most three, largest first).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResourcePeak {
    #[serde(flatten)]
    pub sample: ResourceSample,
    pub processes: Vec<TerminalProcess>,
}

/// The answer of `terminal.resources`: the samples oldest first (a bounded ring, at most
/// `capacity`), `interval_ms` apart, and the peaks since the server started sampling the
/// terminal. Empty without a sample (a terminal that never had a child process while this server
/// ran, or Windows).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TerminalResourcesResult {
    pub interval_ms: u64,
    pub capacity: u32,
    pub samples: Vec<ResourceSample>,
    /// The highest memory, its time and the three processes with the most memory.
    pub memory_peak: Option<ResourcePeak>,
    /// The highest CPU load, its time and the three processes with the most CPU load.
    pub cpu_peak: Option<ResourcePeak>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_request_parses_and_round_trips() {
        let wire = json!({"terminal_id": "t2"});
        let request: TerminalResources = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(request.terminal_id, "t2");
        assert_eq!(serde_json::to_value(&request).unwrap(), wire);
        assert!(serde_json::from_value::<TerminalResources>(json!({})).is_err());
    }

    #[test]
    fn the_answer_parses_and_round_trips() {
        let wire = json!({
            "interval_ms": 10000,
            "capacity": 60,
            "samples": [
                {"at_ms": 1000, "memory_bytes": 4096, "memory_kind": "pss", "cpu_percent": 1.5},
                {"at_ms": 11000, "memory_bytes": 8192, "memory_kind": "rss", "cpu_percent": 0.0},
            ],
            "memory_peak": {
                "at_ms": 11000, "memory_bytes": 8192, "memory_kind": "rss", "cpu_percent": 0.0,
                "processes": [{"pid": 11, "ppid": 10, "command": "node",
                               "memory_bytes": 8192, "memory_kind": "rss", "cpu_percent": 0.0}],
            },
            "cpu_peak": null,
        });
        let answer: TerminalResourcesResult = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(answer.samples.len(), 2);
        assert_eq!(answer.samples[0].memory_kind, MemoryKind::Pss);
        let peak = answer.memory_peak.as_ref().unwrap();
        assert_eq!((peak.sample.at_ms, peak.sample.memory_bytes), (11000, 8192));
        assert_eq!(peak.processes[0].command, "node");
        assert!(answer.cpu_peak.is_none());
        assert_eq!(serde_json::to_value(&answer).unwrap(), wire);
    }

    #[test]
    fn an_empty_answer_parses() {
        let wire = json!({"interval_ms": 10000, "capacity": 60, "samples": [],
                          "memory_peak": null, "cpu_peak": null});
        let answer: TerminalResourcesResult = serde_json::from_value(wire).unwrap();
        assert!(answer.samples.is_empty() && answer.memory_peak.is_none());
    }
}
