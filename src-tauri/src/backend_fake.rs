//! A fake `Backend` for tests of the command layer: it records every call as a line of text and
//! answers from what the test set up; a method it has no answer for panics with its name. It never
//! starts a process or touches a socket.

use std::collections::VecDeque;
use std::sync::Mutex;

use poimen_client::protocol::{
    AgentAnswerResult, AgentGrantAnswer, AgentGrants, AgentTranscript, AgentTranscriptResult,
    TerminalProcess, TerminalResourcesResult, TranscriptState,
};

use serde_json::json;

use crate::agent_session::{AgentSession, PromptOutcome};
use crate::backend::{
    AgentBackend, ApplyRequest, BackendEvent, BackendInfo, LaidOut, LayoutRequest, OnRecord,
    OpenedStream, Outcome, ServerBackend, Snapshot, SpaceBackend, SplitDirection, StartError,
    StreamBackend, StreamRecord, StreamRequest, TerminalBackend,
};
use crate::poimen_server::auto_restart::Auto;

pub struct FakeBackend {
    calls: Mutex<Vec<String>>,
    fail_on: Mutex<Option<String>>,
    /// What `snapshot` returns.
    pub snapshot: Mutex<Snapshot>,
    /// Records `open_stream` delivers before it returns.
    pub records: Mutex<Vec<StreamRecord>>,
    /// What `create_space_with_layout` and `apply_layout` answer; `None`: the fake does not
    /// build layouts.
    pub laid_out: Mutex<Option<LaidOut>>,
    /// What the next `agent_transcript` calls answer, in order; then `no_agent`.
    pub transcripts: Mutex<VecDeque<Result<AgentTranscriptResult, String>>>,
}

impl Default for FakeBackend {
    fn default() -> Self {
        Self {
            calls: Mutex::default(),
            fail_on: Mutex::default(),
            snapshot: Mutex::new(Snapshot::default()),
            records: Mutex::default(),
            laid_out: Mutex::default(),
            transcripts: Mutex::default(),
        }
    }
}

impl FakeBackend {
    /// The recorded calls, oldest first.
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    /// Makes every call whose line starts with `prefix` fail with `boom` (a failed call is not
    /// recorded).
    pub fn fail_on(&self, prefix: &str) {
        *self.fail_on.lock().unwrap() = Some(prefix.to_owned());
    }

    fn record(&self, line: String) -> Result<usize, String> {
        let mut calls = self.calls.lock().unwrap();
        let failing = self
            .fail_on
            .lock()
            .unwrap()
            .as_deref()
            .is_some_and(|prefix| line.starts_with(prefix));
        if failing {
            return Err("boom".into());
        }
        calls.push(line);
        Ok(calls.len() - 1)
    }
}

fn decision_text(decision: Option<&crate::trust::Decision>) -> String {
    match decision {
        None => "-".to_owned(),
        Some(crate::trust::Decision::Trust { hash }) => format!("trust:{hash}"),
        Some(crate::trust::Decision::Without) => "without".to_owned(),
    }
}

fn dir(direction: SplitDirection) -> &'static str {
    match direction {
        SplitDirection::Right => "right",
        SplitDirection::Down => "down",
    }
}

/// A method the fake has no answer for: the test fails and names it.
fn unexpected(method: &str) -> ! {
    panic!("FakeBackend did not expect {method}")
}

impl ServerBackend for FakeBackend {
    fn set_claude_classic_renderer(&self, on: bool) {
        unexpected(&format!("set_claude_classic_renderer {on}"))
    }

    fn ensure_running(&self, auto_start: bool) -> Result<Outcome, StartError> {
        self.record(format!("ensure_running {auto_start}"))
            .map_err(StartError::Other)?;
        Ok(Outcome::AlreadyRunning)
    }

    fn restart_server(&self) -> Result<Outcome, StartError> {
        unexpected("restart_server")
    }

    fn auto_restart_server(&self) -> Result<Auto, StartError> {
        unexpected("auto_restart_server")
    }

    fn stop_server(&self) -> Result<(), StartError> {
        unexpected("stop_server")
    }

    fn info(&self) -> Option<BackendInfo> {
        None
    }

    /// The fake has no server: what goes through the client fails in its caller.
    fn agent_client(&self) -> Option<&poimen_client::Client> {
        None
    }
}

impl SpaceBackend for FakeBackend {
    fn snapshot(&self) -> Result<Snapshot, String> {
        self.record("snapshot".into())?;
        Ok(self.snapshot.lock().unwrap().clone())
    }

    fn create_space_with_layout(
        &self,
        request: LayoutRequest<'_>,
    ) -> Option<Result<LaidOut, String>> {
        let answer = self.laid_out.lock().unwrap().clone()?;
        let decision = decision_text(request.decision);
        let line = format!(
            "create_space_with_layout {} {} {decision} {}",
            request.cwd,
            request.label,
            request.command.unwrap_or("-")
        );
        Some(self.record(line).map(|_| answer))
    }

    fn apply_layout(&self, request: ApplyRequest<'_>) -> Option<Result<LaidOut, String>> {
        let answer = self.laid_out.lock().unwrap().clone()?;
        let line = format!(
            "apply_layout {} {} {} {}",
            request.space_id,
            request.cwd,
            request.preset.unwrap_or("-"),
            decision_text(request.decision)
        );
        Some(self.record(line).map(|_| answer))
    }

    fn focus_space(&self, space_id: &str) -> Result<(), String> {
        self.record(format!("focus {space_id}")).map(drop)
    }

    fn close_space(&self, space_id: &str) -> Result<(), String> {
        self.record(format!("close_space {space_id}")).map(drop)
    }

    fn rename_space(&self, space_id: &str, label: &str) -> Result<(), String> {
        self.record(format!("rename_space {space_id} {label}"))
            .map(drop)
    }

    fn set_space_status(
        &self,
        space_id: &str,
        status: &str,
        before: Option<&str>,
    ) -> Result<(), String> {
        self.record(format!(
            "set_space_status {space_id} {status} {}",
            before.unwrap_or("-")
        ))
        .map(drop)
    }

    fn close_tab(&self, tab_id: &str) -> Result<(), String> {
        self.record(format!("close_tab {tab_id}")).map(drop)
    }

    fn rename_tab(&self, tab_id: &str, name: &str) -> Result<(), String> {
        self.record(format!("rename_tab {tab_id} {name}")).map(drop)
    }

    fn resize_split(&self, tab_id: &str, split_id: &str, ratio: f64) -> Result<(), String> {
        self.record(format!("resize_split {tab_id} {split_id} {ratio}"))
            .map(drop)
    }

    fn focus_tab(&self, tab_id: &str, terminal_id: &str) -> Result<(), String> {
        self.record(format!("focus_tab {tab_id} {terminal_id}"))
            .map(drop)
    }
}

impl TerminalBackend for FakeBackend {
    fn terminal_processes(&self, _: &str) -> Result<Vec<TerminalProcess>, String> {
        unexpected("terminal_processes")
    }

    fn terminal_resources(&self, _: &str) -> Result<TerminalResourcesResult, String> {
        unexpected("terminal_resources")
    }

    fn create_terminal(&self, space_id: &str, cwd: Option<&str>) -> Result<Option<String>, String> {
        let n = self.record(format!("create_terminal {space_id} {}", cwd.unwrap_or("-")))?;
        Ok(Some(format!("{space_id}:t{n}")))
    }

    fn create_program_terminal(
        &self,
        space_id: &str,
        cwd: &str,
        name: &str,
        argv: &[String],
    ) -> Result<Option<String>, String> {
        let n = self.record(format!(
            "create_program_terminal {space_id} {cwd} {name} {}",
            argv.join(" ")
        ))?;
        Ok(Some(format!("{space_id}:t{n}")))
    }

    fn create_program_terminal_env(
        &self,
        space_id: &str,
        cwd: &str,
        name: &str,
        argv: &[String],
        env: std::collections::BTreeMap<String, String>,
    ) -> Result<Option<String>, String> {
        let env: String = env.iter().map(|(k, v)| format!(" {k}={v}")).collect();
        let n = self.record(format!(
            "create_program_terminal_env {space_id} {cwd} {name} {}{env}",
            argv.join(" ")
        ))?;
        Ok(Some(format!("{space_id}:t{n}")))
    }

    fn split(
        &self,
        target: &str,
        direction: SplitDirection,
        cwd: Option<&str>,
        ratio: Option<f64>,
    ) -> Result<Option<String>, String> {
        let ratio = ratio.map_or("-".to_owned(), |r| r.to_string());
        let n = self.record(format!(
            "split {target} {} {} {ratio}",
            dir(direction),
            cwd.unwrap_or("-")
        ))?;
        // The id depends on the number of calls so far, like a server that numbers its panes.
        Ok(Some(format!("w1:p{}", n + 10)))
    }

    fn close_terminal(&self, terminal_id: &str) -> Result<(), String> {
        self.record(format!("close_terminal {terminal_id}"))
            .map(drop)
    }

    fn restart_terminal(&self, _: &str) -> Result<Option<String>, String> {
        unexpected("restart_terminal")
    }

    fn rename_terminal(&self, terminal_id: &str, label: Option<&str>) -> Result<(), String> {
        self.record(format!("rename {terminal_id} {}", label.unwrap_or("-")))
            .map(drop)
    }

    fn send_input(&self, terminal_id: &str, text: &str) -> Result<(), String> {
        self.record(format!("input {terminal_id} {text}")).map(drop)
    }

    fn send_text(&self, terminal_id: &str, text: &str) -> Result<(), String> {
        self.record(format!("text {terminal_id} {text}")).map(drop)
    }

    fn terminal_draft(&self, terminal_id: &str, draft: bool) -> Result<(), String> {
        self.record(format!("draft {terminal_id} {draft}"))
            .map(drop)
    }
}

impl AgentBackend for FakeBackend {
    fn mark_seen(&self, terminal_id: &str) -> Result<(), String> {
        self.record(format!("mark_seen {terminal_id}")).map(drop)
    }

    fn agent_start(
        &self,
        terminal_id: &str,
        kind: &str,
        name: Option<&str>,
        args: &[String],
        account: Option<&crate::backend::AccountChoice>,
        _under: &str,
    ) -> Result<(), String> {
        self.record(format!(
            "agent_start {terminal_id} {kind} {} {}{}",
            name.unwrap_or("-"),
            args.join(","),
            account
                .map(|a| format!(" account={}", a.name))
                .unwrap_or_default()
        ))
        .map(drop)
    }

    fn agent_rename(&self, target: &str, name: Option<&str>) -> Result<(), String> {
        self.record(format!("agent_rename {target} {}", name.unwrap_or("-")))
            .map(drop)
    }

    fn agent_prompt(&self, target: &str, text: &str) -> PromptOutcome {
        match self.record(format!("agent_prompt {target} {text}")) {
            Ok(_) => PromptOutcome::Started {
                status: "working".into(),
            },
            Err(message) => PromptOutcome::Failed { message },
        }
    }

    fn agent_answer(
        &self,
        target: &str,
        question_id: &str,
        choice: &str,
    ) -> Result<AgentAnswerResult, String> {
        self.record(format!("agent_answer {target} {question_id} {choice}"))?;
        Ok(AgentAnswerResult {
            answered: true,
            refused: None,
        })
    }

    fn agent_confirm_answer(&self, _: &str, _: bool) -> Result<(), String> {
        unexpected("agent_confirm_answer")
    }

    fn agent_grant_answer(&self, _: &AgentGrantAnswer) -> Result<(), String> {
        unexpected("agent_grant_answer")
    }

    fn agent_grant_revoke(&self, _: &str) -> Result<(), String> {
        unexpected("agent_grant_revoke")
    }

    fn agent_grants(&self) -> Result<AgentGrants, String> {
        unexpected("agent_grants")
    }

    fn agent_session(&self, terminal_id: &str) -> Result<Option<AgentSession>, String> {
        self.record(format!("agent_session {terminal_id}"))?;
        Ok(None)
    }

    fn agent_transcript(&self, request: &AgentTranscript) -> Result<AgentTranscriptResult, String> {
        let option = if request.main_entries {
            " main_entries"
        } else {
            ""
        };
        self.record(format!(
            "agent_transcript {} {} {}{option}",
            request.terminal_id, request.follower, request.restart
        ))?;
        let next = self.transcripts.lock().unwrap().pop_front();
        next.unwrap_or_else(|| {
            Ok(AgentTranscriptResult {
                state: TranscriptState::NoAgent,
                reason: None,
                session: None,
                fresh: false,
                updates: Vec::new(),
            })
        })
    }
}

impl StreamBackend for FakeBackend {
    fn open_stream(
        &self,
        request: StreamRequest<'_>,
        on_record: OnRecord,
    ) -> Result<OpenedStream, String> {
        self.record(format!(
            "open {:?} {} {}",
            request.mode, request.target, request.takeover
        ))?;
        for record in self.records.lock().unwrap().drain(..) {
            on_record(1, record);
        }
        Ok(OpenedStream { id: 1 })
    }

    fn stream_input(&self, id: u32, text: &str) -> Result<(), String> {
        self.record(format!("stream_input {id} {text}")).map(drop)
    }

    fn stream_resize(&self, id: u32, cols: u16, rows: u16) -> Result<(), String> {
        self.record(format!("stream_resize {id} {cols}x{rows}"))
            .map(drop)
    }

    fn close_stream(&self, id: u32) {
        let _ = self.record(format!("close_stream {id}"));
    }

    fn close_streams(&self) {
        let _ = self.record("close_streams".into());
    }

    fn watch(&self, emit: &dyn Fn(&BackendEvent)) {
        emit(&BackendEvent {
            kind: "poimen.connected".into(),
            data: json!(null),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "FakeBackend did not expect restart_terminal")]
    fn a_method_without_an_answer_fails_the_test_and_is_named() {
        let _ = FakeBackend::default().restart_terminal("t1");
    }
}
