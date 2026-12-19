//! The last state of each machine as the views got it, for a view that starts listening after the
//! core sent it (the webview loads while the first lists arrive): the last answer of each list and
//! the status events since the last `terminal.list`, one per terminal (each carries the whole
//! agent), so it stays as small as the machine's terminal list.

use crate::machine_conn::Data;

#[derive(Debug, Default)]
pub struct Replay {
    spaces: Option<Data>,
    terminals: Option<Data>,
    statuses: Vec<Data>,
}

/// The terminal a status event is about.
fn terminal_of(data: &Data) -> Option<&str> {
    match data {
        Data::Event { data, .. } => data["terminal_id"].as_str(),
        Data::Answer { .. } => None,
    }
}

impl Replay {
    pub fn record(&mut self, data: &Data) {
        match data {
            Data::Answer { method, .. } if method == "space.list" => {
                self.spaces = Some(data.clone());
            }
            Data::Answer { method, .. } if method == "terminal.list" => {
                self.terminals = Some(data.clone());
                self.statuses.clear();
            }
            Data::Answer { .. } => {}
            Data::Event { .. } => {
                let terminal = terminal_of(data);
                self.statuses.retain(|d| terminal_of(d) != terminal);
                self.statuses.push(data.clone());
            }
        }
    }

    /// What a view applies, in order, to reach the state the views got.
    pub fn data(&self) -> Vec<Data> {
        self.spaces
            .iter()
            .chain(&self.terminals)
            .chain(&self.statuses)
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn answer(method: &str, n: u64) -> Data {
        Data::Answer {
            method: method.into(),
            result: json!({ "n": n }),
        }
    }

    fn status(terminal: &str, status: &str) -> Data {
        Data::Event {
            event: "agent.status_changed".into(),
            data: json!({ "terminal_id": terminal, "status": status }),
        }
    }

    #[test]
    fn it_keeps_the_last_lists_and_the_last_status_of_each_terminal_since_the_terminal_list() {
        let mut replay = Replay::default();
        assert!(replay.data().is_empty());
        replay.record(&status("t0", "working"));
        replay.record(&answer("space.list", 1));
        replay.record(&answer("terminal.list", 1));
        replay.record(&status("t1", "working"));
        replay.record(&status("t2", "working"));
        replay.record(&status("t1", "blocked"));
        replay.record(&answer("space.list", 2));
        assert_eq!(
            replay.data(),
            [
                answer("space.list", 2),
                answer("terminal.list", 1),
                status("t2", "working"),
                status("t1", "blocked"),
            ]
        );
        // A new terminal list holds every status already.
        replay.record(&answer("terminal.list", 2));
        assert_eq!(
            replay.data(),
            [answer("space.list", 2), answer("terminal.list", 2)]
        );
    }
}
