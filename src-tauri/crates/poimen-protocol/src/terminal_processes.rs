//! `terminal.processes` (#1608): the processes of a terminal's tree, the child of its PTY host
//! and all its descendants, with memory and CPU load, read when the request asks and never in the
//! background. A server that predates it answers `unknown_method`.

use serde::{Deserialize, Serialize};

/// `terminal.processes`: the process tree of `terminal_id`. Answers
/// [`TerminalProcessesResult`]; `not_found` for an unknown terminal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalProcesses {
    pub terminal_id: String,
}

/// What [`TerminalProcess::memory_bytes`] measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryKind {
    /// Proportional set size: the resident memory with each shared page split among the
    /// processes that map it (Linux, `/proc/<pid>/smaps_rollup`).
    Pss,
    /// Resident set size: shared pages counted in full for every process (`ps`).
    Rss,
}

/// One process of the tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerminalProcess {
    pub pid: u32,
    /// The parent; for the first process (the host's child) the PTY host.
    pub ppid: u32,
    /// The command name, without arguments or directory (`ps` `comm`).
    pub command: String,
    pub memory_bytes: u64,
    pub memory_kind: MemoryKind,
    /// Percent of one core, as `ps` `%cpu` gives it (procps: the average over the process's
    /// lifetime; macOS: a decayed recent load).
    pub cpu_percent: f64,
}

/// The answer of `terminal.processes`: the host's child first, then its descendants. Empty for
/// an exited terminal and where the table cannot be read (Windows).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TerminalProcessesResult {
    pub processes: Vec<TerminalProcess>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_request_parses_and_round_trips() {
        let wire = json!({"terminal_id": "t2"});
        let request: TerminalProcesses = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(request.terminal_id, "t2");
        assert_eq!(serde_json::to_value(&request).unwrap(), wire);
        assert!(serde_json::from_value::<TerminalProcesses>(json!({})).is_err());
    }

    #[test]
    fn the_answer_parses_and_round_trips() {
        let wire = json!({"processes": [
            {"pid": 10, "ppid": 1, "command": "sh", "memory_bytes": 4096,
             "memory_kind": "pss", "cpu_percent": 0.0},
            {"pid": 11, "ppid": 10, "command": "node", "memory_bytes": 1_048_576,
             "memory_kind": "rss", "cpu_percent": 12.5},
        ]});
        let answer: TerminalProcessesResult = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(answer.processes.len(), 2);
        assert_eq!(answer.processes[0].memory_kind, MemoryKind::Pss);
        assert_eq!(
            answer.processes[1],
            TerminalProcess {
                pid: 11,
                ppid: 10,
                command: "node".into(),
                memory_bytes: 1_048_576,
                memory_kind: MemoryKind::Rss,
                cpu_percent: 12.5,
            }
        );
        assert_eq!(serde_json::to_value(&answer).unwrap(), wire);
        let empty: TerminalProcessesResult =
            serde_json::from_value(json!({"processes": []})).unwrap();
        assert!(empty.processes.is_empty());
        assert!(serde_json::from_value::<MemoryKind>(json!("vss")).is_err());
    }
}
