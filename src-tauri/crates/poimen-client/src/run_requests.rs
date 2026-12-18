//! `run.command` (#1600): a command to an agent run on the server's machine. A server that
//! predates it answers `unknown_method` ([`ClientError::is_unknown_method`]). Also `sandbox.allow`
//! (#2165), the other control of a run.

use crate::{Client, ClientError, to_value};
use poimen_protocol::{RunCommand, RunCommandResult, SandboxAllow};
use serde_json::Value;

impl Client {
    /// Has the server write the command file of `params`; returns the command id the run's
    /// `command.*` events name. The command takes effect only when those events say so.
    pub fn run_command(&self, params: &RunCommand) -> Result<RunCommandResult, ClientError> {
        self.typed("run.command", to_value(params), None)
    }

    /// Adds `host` to the sandbox hosts of the server's user.
    pub fn sandbox_allow(&self, host: &str) -> Result<(), ClientError> {
        let params = SandboxAllow { host: host.into() };
        let _: Value = self.typed("sandbox.allow", to_value(&params), None)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::Client;
    use crate::test_socket::temp_socket;
    use crate::tests::fake_server;
    use poimen_protocol::{RunCommand, RunCommandKind};

    fn stop() -> RunCommand {
        RunCommand {
            run: "r1".into(),
            command: RunCommandKind::Stop { when: "now".into() },
        }
    }

    #[test]
    fn run_command_sends_the_run_and_the_command_and_reads_the_id() {
        let (_dir, path) = temp_socket("run-command");
        let server = fake_server(&path, vec![r#"{"id":"$ID","result":{"id":"c1"}}"#.into()]);
        assert_eq!(Client::new(&path).run_command(&stop()).unwrap().id, "c1");
        let sent = server.join().unwrap();
        assert!(sent.contains(r#""method":"run.command""#), "{sent}");
        assert!(sent.contains(r#""run":"r1""#), "{sent}");
        assert!(sent.contains(r#""type":"run.stop""#), "{sent}");
    }

    #[test]
    fn an_older_server_answers_unknown_method() {
        let (_dir, path) = temp_socket("run-command-old");
        let server = fake_server(
            &path,
            vec![r#"{"id":"$ID","error":{"code":"unknown_method","message":"no"}}"#.into()],
        );
        let error = Client::new(&path).run_command(&stop()).unwrap_err();
        assert!(error.is_unknown_method(), "{error}");
        server.join().unwrap();
    }
}
