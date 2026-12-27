//! Reads the `agents.log` of a test server, whose state file is `<dir>/state/server.json`.

use std::path::Path;

use serde_json::Value;

pub fn lines(dir: &Path) -> Vec<Value> {
    let path = dir.join("state").join("agents.log");
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

/// The lines of `event`.
pub fn of(dir: &Path, event: &str) -> Vec<Value> {
    let all = lines(dir);
    all.into_iter().filter(|l| l["event"] == event).collect()
}
