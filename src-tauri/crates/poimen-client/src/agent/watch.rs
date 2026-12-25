//! The wait on an agent's status: the server's events, never a poll.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use poimen_protocol::verify::Verify;
use poimen_protocol::{AgentStatus, Event, Terminal, TerminalStatus};

use crate::{Client, ClientError, EventStream};

/// How often a wait that can be cancelled looks at its cancel flag.
pub const CANCEL_TICK: Duration = Duration::from_millis(50);

impl Client {
    /// A new subscription in place of one that ended, after a short pause so that a server
    /// which ends them at once is not asked without end. `ended` is returned when there is no
    /// server to subscribe to.
    pub fn resubscribe(&self, ended: ClientError) -> Result<EventStream, ClientError> {
        std::thread::sleep(CANCEL_TICK);
        self.subscribe().map_err(|_| ended)
    }
}

/// What a wait on an agent ended with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watched {
    /// The last status seen (`gone` for a closed or exited terminal).
    pub status: AgentStatus,
    /// The blocked message, while the status is `blocked`.
    pub message: Option<String>,
    /// The deadline ended the wait.
    pub timed_out: bool,
    /// The terminal's command runs and reports no agent status, so `status` says nothing; only
    /// with [`watch_exit_until`].
    pub running: bool,
    /// The exit code of the process, when its exit ended the wait; only with
    /// [`watch_exit_until`].
    pub exit_code: Option<u32>,
    /// The verify of a report is open ([`holds_done`]): a `done` is not the end of a wait of
    /// [`watch_exit_until`] yet. Only set there.
    pub verifying: bool,
}

/// Whether `verify` keeps a wait from ending on `done`: its result is open and it checks a
/// dispatch.
pub fn holds_done(verify: &Verify) -> bool {
    verify.pending() && verify.dispatch.is_some()
}

impl Watched {
    /// What a wait that follows commands (#2304) sees in the listed terminal `t`: a terminal
    /// started with a command and without an agent status is `running` until it exits; an exited
    /// one is `gone` unless its program reported `done` or `error`.
    pub fn of_command_terminal(t: &Terminal) -> Watched {
        let agent = t.agent.as_ref();
        let mut status = agent.map_or(AgentStatus::Gone, |a| a.status);
        let exited = t.status == TerminalStatus::Exited;
        if exited && !matches!(status, AgentStatus::Done | AgentStatus::Error) {
            status = AgentStatus::Gone;
        }
        Watched {
            status,
            message: agent
                .filter(|_| status == AgentStatus::Blocked)
                .and_then(|a| a.message.clone()),
            timed_out: false,
            running: !exited && t.from_command && agent.is_none(),
            exit_code: t.exit_code,
            verifying: t.verify.as_ref().is_some_and(holds_done),
        }
    }
}

/// Waits for the agent of `terminal` to reach a status `is_final` accepts, or for the terminal to
/// close or exit (`gone`), or for `deadline`. It subscribes to the server's events before it reads
/// the status, so no change is missed, and never polls. `on_status` sees the status now and every
/// change after it. `None` when the terminal is unknown.
pub fn watch_agent(
    client: &Client,
    terminal: &str,
    deadline: Option<Instant>,
    is_final: impl Fn(AgentStatus) -> bool,
    on_status: impl FnMut(AgentStatus),
) -> Result<Option<Watched>, ClientError> {
    let never = AtomicBool::new(false);
    watch_agent_until(client, terminal, deadline, &never, is_final, on_status)
}

/// [`watch_agent`] that another thread ends early by setting `cancel`: the wait then returns
/// within [`CANCEL_TICK`], as at its deadline.
pub fn watch_agent_until(
    client: &Client,
    terminal: &str,
    deadline: Option<Instant>,
    cancel: &AtomicBool,
    is_final: impl Fn(AgentStatus) -> bool,
    on_status: impl FnMut(AgentStatus),
) -> Result<Option<Watched>, ClientError> {
    watch(
        client, terminal, deadline, cancel, false, is_final, on_status,
    )
}

/// [`watch_agent_until`] for the wait tools: a running terminal started with a command and without
/// an agent status does not count as `gone` until it exits ([`Watched::of_command_terminal`]),
/// and a `done` whose verify is open ([`holds_done`]) does not end the wait until it is closed.
pub fn watch_exit_until(
    client: &Client,
    terminal: &str,
    deadline: Option<Instant>,
    cancel: &AtomicBool,
    is_final: impl Fn(AgentStatus) -> bool,
) -> Result<Option<Watched>, ClientError> {
    watch(client, terminal, deadline, cancel, true, is_final, |_| {})
}

fn watch(
    client: &Client,
    terminal: &str,
    deadline: Option<Instant>,
    cancel: &AtomicBool,
    follow_command: bool,
    is_final: impl Fn(AgentStatus) -> bool,
    mut on_status: impl FnMut(AgentStatus),
) -> Result<Option<Watched>, ClientError> {
    let mut stream = client.subscribe()?;
    // Ends the subscription, and with it the reader thread, however the wait returns.
    let mut _subscription = stream.close_on_drop();
    let Some(t) = client
        .list_terminals(None)?
        .into_iter()
        .find(|t| t.id == terminal)
    else {
        return Ok(None);
    };
    let message_of = |status: AgentStatus, message: Option<String>| {
        message.filter(|_| status == AgentStatus::Blocked)
    };
    let from_command = follow_command && t.from_command;
    let state_of = |t: Terminal| {
        if follow_command {
            Watched::of_command_terminal(&t)
        } else {
            let now = t.agent.as_ref().map_or(AgentStatus::Gone, |a| a.status);
            Watched {
                status: now,
                message: message_of(now, t.agent.and_then(|a| a.message)),
                timed_out: false,
                running: false,
                exit_code: None,
                verifying: false,
            }
        }
    };
    let ends = |w: &Watched| {
        !w.running && is_final(w.status) && !(w.verifying && w.status == AgentStatus::Done)
    };
    let mut last = state_of(t);
    on_status(last.status);
    if ends(&last) {
        return Ok(Some(last));
    }
    // A deadline that has passed (a poll with `timeout_s` 0) ends the wait here: the stream is
    // dropped with this call, no thread holds it (#1301).
    if deadline.is_some_and(|at| at <= Instant::now()) {
        last.timed_out = true;
        return Ok(Some(last));
    }
    loop {
        // The stream blocks in a thread of its own so the wait can end at the deadline.
        let (tx, rx) = mpsc::channel();
        stream.forward(move |event| tx.send(event).is_ok());
        let ended = loop {
            if cancel.load(Ordering::Relaxed) {
                last.timed_out = true;
                return Ok(Some(last));
            }
            let slice = deadline.map_or(CANCEL_TICK, |at| {
                at.saturating_duration_since(Instant::now())
                    .min(CANCEL_TICK)
            });
            let event = match rx.recv_timeout(slice) {
                Ok(Ok(event)) => event,
                Ok(Err(e)) => break e,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if deadline.is_some_and(|at| at <= Instant::now()) {
                        last.timed_out = true;
                        return Ok(Some(last));
                    }
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    break ClientError::Protocol("the event stream ended".into());
                }
            };
            match event {
                Event::AgentStatusChanged {
                    terminal_id,
                    status,
                    message,
                    ..
                } if terminal_id == terminal => {
                    on_status(status);
                    last = Watched {
                        status,
                        message: message_of(status, message),
                        timed_out: false,
                        // The agent ended, its command may still run.
                        running: from_command && status == AgentStatus::Gone,
                        exit_code: None,
                        verifying: last.verifying,
                    };
                    if ends(&last) {
                        return Ok(Some(last));
                    }
                }
                Event::TerminalVerifyChanged {
                    terminal_id,
                    verify,
                } if follow_command && terminal_id == terminal => {
                    last.verifying = holds_done(&verify);
                    if ends(&last) {
                        return Ok(Some(last));
                    }
                }
                Event::TerminalClosed { terminal_id, .. } if terminal_id == terminal => {
                    on_status(AgentStatus::Gone);
                    return Ok(Some(gone(None)));
                }
                Event::TerminalExited {
                    terminal_id,
                    exit_code,
                } if terminal_id == terminal => {
                    on_status(AgentStatus::Gone);
                    return Ok(Some(gone(exit_code.filter(|_| follow_command))));
                }
                _ => {}
            }
        };
        // The server ended the subscription (it fell behind, #2528) or is gone: subscribe
        // again, then read the status, so that no change is missed.
        stream = client.resubscribe(ended)?;
        _subscription = stream.close_on_drop();
        let listed = client.list_terminals(None)?;
        let Some(t) = listed.into_iter().find(|t| t.id == terminal) else {
            on_status(AgentStatus::Gone);
            return Ok(Some(gone(None)));
        };
        if !follow_command && t.status == TerminalStatus::Exited {
            on_status(AgentStatus::Gone);
            return Ok(Some(gone(None)));
        }
        let now = state_of(t);
        if now.status != last.status {
            on_status(now.status);
        }
        last = now;
        if ends(&last) {
            return Ok(Some(last));
        }
        if deadline.is_some_and(|at| at <= Instant::now()) {
            last.timed_out = true;
            return Ok(Some(last));
        }
    }
}

/// The end of a wait on a terminal that closed or exited.
fn gone(exit_code: Option<u32>) -> Watched {
    Watched {
        status: AgentStatus::Gone,
        message: None,
        timed_out: false,
        running: false,
        exit_code,
        verifying: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use poimen_protocol::verify::VerifyStatus;

    #[test]
    fn only_an_open_verify_of_a_dispatch_holds_a_done() {
        let verify = |status, dispatch: Option<&str>| Verify {
            status,
            command: "make".into(),
            exit_code: None,
            tail: Vec::new(),
            terminal: None,
            started_at: 0,
            ended_at: None,
            timeout_ms: 1,
            dispatch: dispatch.map(str::to_owned),
            send_back: false,
            returns: 0,
            on_demand: false,
        };
        assert!(holds_done(&verify(VerifyStatus::Running, Some("d1"))));
        assert!(holds_done(&verify(VerifyStatus::Returned, Some("d1"))));
        assert!(!holds_done(&verify(VerifyStatus::Running, None)));
        assert!(!holds_done(&verify(VerifyStatus::Passed, Some("d1"))));
    }
}
