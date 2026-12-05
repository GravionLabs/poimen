//! The terminal reads: `terminal.list` and `terminal.processes` (#1608), the processes of a
//! terminal's tree with memory and CPU load. A server that predates `terminal.processes` answers
//! `unknown_method` ([`ClientError::is_unknown_method`]).

use crate::{Client, ClientError, to_value};
use poimen_protocol::{Terminal, TerminalList, TerminalProcess, TerminalProcesses};

impl Client {
    pub fn list_terminals(&self, space_id: Option<&str>) -> Result<Vec<Terminal>, ClientError> {
        self.typed(
            "terminal.list",
            to_value(&TerminalList {
                space_id: space_id.map(str::to_string),
            }),
            Some("terminals"),
        )
    }

    /// The processes of `terminal_id`'s tree, the host's child first; empty for an exited
    /// terminal, `not_found` for an unknown one.
    pub fn terminal_processes(
        &self,
        terminal_id: &str,
    ) -> Result<Vec<TerminalProcess>, ClientError> {
        let params = to_value(&TerminalProcesses {
            terminal_id: terminal_id.to_owned(),
        });
        self.typed("terminal.processes", params, Some("processes"))
    }
}

#[cfg(test)]
mod tests {
    use crate::Client;
    use crate::test_socket::temp_socket;
    use crate::tests::fake_server;
    use poimen_protocol::MemoryKind;

    #[test]
    fn terminal_processes_sends_the_id_and_reads_the_list() {
        let (_dir, path) = temp_socket("procs");
        let server = fake_server(
            &path,
            vec![r#"{"id":"$ID","result":{"processes":[{"pid":10,"ppid":1,"command":"sh","memory_bytes":4096,"memory_kind":"pss","cpu_percent":1.5}]}}"#.into()],
        );
        let list = Client::new(&path).terminal_processes("t2").unwrap();
        assert_eq!((list[0].pid, list[0].memory_kind), (10, MemoryKind::Pss));
        let sent = server.join().unwrap();
        assert!(sent.contains(r#""method":"terminal.processes""#), "{sent}");
        assert!(sent.contains(r#""terminal_id":"t2""#), "{sent}");
    }

    #[test]
    fn an_older_server_answers_unknown_method() {
        let (_dir, path) = temp_socket("procs-old");
        let server = fake_server(
            &path,
            vec![r#"{"id":"$ID","error":{"code":"unknown_method","message":"no"}}"#.into()],
        );
        let error = Client::new(&path).terminal_processes("t2").unwrap_err();
        assert!(error.is_unknown_method(), "{error}");
        server.join().unwrap();
    }
}
