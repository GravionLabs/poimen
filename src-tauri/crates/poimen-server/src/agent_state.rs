//! Agent status events and the reset of a failed turn (#1110).

use std::sync::Arc;
use std::time::{Duration, Instant};

use poimen_protocol::status::TerminalMarkSeen as MarkSeen;
use poimen_protocol::{
    AgentInfo, AgentStatus, Event, TerminalReportAgent, TerminalReportModel, TerminalStatus,
};
use serde_json::json;

use crate::{ApiResult, Inner, Server, Shared, TerminalEntry, lock, now_millis, terminal_mut};

impl TerminalEntry {
    /// `info.hook_agent` (#1314): the kind of the hook agent behind a program status; true when
    /// it changed.
    pub(crate) fn sync_hook_agent(&mut self) -> bool {
        let hooks = self.osc.as_ref().and(self.hook_agent.as_ref());
        let kind = hooks.and_then(|a| a.agent.clone());
        let changed = kind != self.info.hook_agent;
        self.info.hook_agent = kind;
        changed
    }

    /// While a program status applies, it carries the session id and model the hooks reported
    /// (#1896), so the transcript of the agent behind it is still found; true when they changed.
    pub(crate) fn sync_hook_session(&mut self) -> bool {
        let Some(osc) = self.osc.as_mut() else {
            return false;
        };
        let hook = self.hook_agent.as_ref();
        let session = hook.and_then(|a| a.session_id.clone());
        let model = hook.and_then(|a| a.model.clone());
        if osc.session_id == session && osc.model == model {
            return false;
        }
        osc.session_id.clone_from(&session);
        osc.model.clone_from(&model);
        if let Some(agent) = self.info.agent.as_mut() {
            agent.session_id = session;
            agent.model = model;
        }
        true
    }

    /// Whether `info.agent` is the program's own report, also once the process is gone and only
    /// the history is left.
    pub(crate) fn program_status(&self) -> bool {
        let ended = self.host.is_none() && self.info.agent_source.as_deref() == Some("osc7501");
        self.osc.is_some() || ended
    }

    /// Keeps `info.agent_source` and the status history (#1153) in line with `info.agent`: a
    /// change of status or source adds a record (at most `MAX_STATUS_HISTORY`, oldest dropped).
    pub(crate) fn track_status(&mut self, now_ms: u64) {
        self.sync_hook_agent();
        self.sync_hook_session();
        let source = self.info.agent.as_ref().map(|a| {
            if self.osc.is_some() {
                "osc7501".to_string()
            } else {
                a.agent.clone().unwrap_or_default()
            }
        });
        self.info.agent_source.clone_from(&source);
        let (status, message) = self
            .info
            .agent
            .as_ref()
            .map_or((AgentStatus::Gone, None), |a| (a.status, a.message.clone()));
        let last = self.info.status_history.last();
        let same = last.is_some_and(|l| l.status == status && l.source == source);
        let nothing = last.is_none() && self.info.agent.is_none();
        if same || nothing {
            return;
        }
        self.info
            .status_history
            .push(poimen_protocol::StatusChange {
                at: now_ms,
                status,
                source,
                message,
            });
        let over = self
            .info
            .status_history
            .len()
            .saturating_sub(poimen_protocol::MAX_STATUS_HISTORY);
        self.info.status_history.drain(..over);
    }
}

impl Server {
    /// The silent sweep (#898) as a function of `(now_ms, minutes)` (`minutes` is
    /// `agents.silentAfter`); for tests, which have no clock to wait for and give `serve` the
    /// server.
    #[doc(hidden)]
    pub fn silent_sweep(&self) -> impl Fn(u64, u64) + Send + Sync + 'static {
        let shared = Arc::clone(&self.shared);
        move |now_ms, minutes| shared.mark_silent(now_ms, minutes)
    }
}

impl Shared {
    /// Keeps a hook report that arrives behind a program status. The visible status stays; the
    /// event only goes out when the kind, session or model of the hook agent changed, so a client
    /// reads it again.
    pub(crate) fn keep_hook_agent(&self, entry: &mut TerminalEntry, next: Option<AgentInfo>) {
        entry.hook_agent = next;
        let session = entry.sync_hook_session();
        if entry.sync_hook_agent() | session {
            self.publish(agent_event(&entry.info.id, entry.info.agent.as_ref()));
        }
    }

    /// Marks the agents silent that are `working` and sent no report for `minutes` (`0` is off,
    /// #898). The mark is set once (one `agent.status_changed`, one write); only a report or
    /// another status clears it. `now_ms` is a parameter so tests need no waiting.
    pub(crate) fn mark_silent(&self, now_ms: u64, minutes: u64) {
        if minutes == 0 {
            return;
        }
        let limit = minutes.saturating_mul(60_000);
        let mut inner = lock(&self.inner);
        let mut changed = false;
        for entry in &mut inner.terminals {
            if entry.info.status == TerminalStatus::Exited {
                continue;
            }
            let Some(agent) = entry.info.agent.as_mut() else {
                continue;
            };
            let Some(reported) = agent.reported_at else {
                continue;
            };
            if agent.status != AgentStatus::Working
                || agent.silent_since.is_some()
                || now_ms.saturating_sub(reported) < limit
            {
                continue;
            }
            agent.silent_since = Some(now_ms);
            changed = true;
            let event = agent_event(&entry.info.id, entry.info.agent.as_ref());
            self.publish(event);
        }
        if changed {
            self.persist(&inner);
        }
    }
}

/// `terminal.mark_seen` (#1369): a client saw the status of the agent. Sets `seen_at` (always
/// after `status_since`), which the next status change makes stale; a terminal without an agent
/// or one already seen answers without a change and an event.
pub(crate) fn mark_seen(shared: &Shared, p: MarkSeen) -> crate::ApiResult {
    let mut inner = lock(&shared.inner);
    let entry = crate::terminal_mut(&mut inner, &p.terminal_id)?;
    let Some(agent) = entry.info.agent.as_mut() else {
        return Ok(serde_json::json!({ "marked": false }));
    };
    let since = agent.status_since.unwrap_or(0);
    if agent.seen_at.is_some_and(|at| at > since) {
        return Ok(serde_json::json!({ "marked": false }));
    }
    let at = now_millis().max(since + 1);
    agent.seen_at = Some(at);
    if let Some(osc) = entry.osc.as_mut() {
        osc.seen_at = Some(at);
    }
    let event = agent_event(&p.terminal_id, entry.info.agent.as_ref());
    shared.publish(event);
    shared.persist(&inner);
    Ok(serde_json::json!({ "marked": true }))
}

/// The event for the agent of a terminal; no agent is `gone`.
pub(crate) fn agent_event(terminal_id: &str, agent: Option<&AgentInfo>) -> Event {
    Event::AgentStatusChanged {
        terminal_id: terminal_id.to_string(),
        status: agent.map_or(AgentStatus::Gone, |a| a.status),
        agent: agent.and_then(|a| a.agent.clone()),
        session_id: agent.and_then(|a| a.session_id.clone()),
        message: agent.and_then(|a| a.message.clone()),
        message_at: agent.and_then(|a| a.message_at),
        progress: agent.and_then(|a| a.progress),
        kind: agent.and_then(|a| a.kind.clone()),
        tone: agent.and_then(|a| a.tone.clone()),
        title: agent.and_then(|a| a.title.clone()),
        silent_since: agent.and_then(|a| a.silent_since),
    }
}

/// A failed turn (`error`) ends when the user moves on: input with Enter (a prompt, a command
/// such as `clear`) sets the status to `idle`. A new turn is reported by the hooks as
/// `working` anyway. A program that reports its own status (OSC 7501) owns it and is left alone.
pub(crate) fn reset_error_on_input(
    shared: &Shared,
    inner: &mut Inner,
    terminal_id: &str,
    data: &str,
) {
    if !data.contains(['\r', '\n']) {
        return;
    }
    let Some(entry) = inner
        .terminals
        .iter_mut()
        .find(|t| t.info.id == terminal_id)
    else {
        return;
    };
    if entry.osc.is_some() {
        return;
    }
    let Some(agent) = entry
        .info
        .agent
        .as_mut()
        .filter(|a| a.status == AgentStatus::Error)
    else {
        return;
    };
    let now = now_millis();
    agent.status = AgentStatus::Idle;
    agent.message = None;
    agent.message_at = None;
    agent.status_since = Some(now);
    agent.reported_at = Some(now);
    entry.track_status(now);
    shared.publish(agent_event(terminal_id, entry.info.agent.as_ref()));
    shared.persist(inner);
}

/// The model after a report (#1396): the one it names (cleaned), else the known one of the same
/// session (a report without a session id is the same session); a new
/// session id without a model clears it.
pub(crate) fn reported_model(
    previous: Option<&AgentInfo>,
    p: &TerminalReportAgent,
) -> Option<String> {
    p.model
        .as_deref()
        .and_then(poimen_protocol::clean_message)
        .or_else(|| {
            previous
                .filter(|a| p.session_id.is_none() || a.session_id == p.session_id)
                .and_then(|a| a.model.clone())
        })
}

impl Shared {
    /// `terminal.report_model` (`PostModelSwitch`, #1396): the agent as it was with the new model.
    /// Status, text, times and session stay; a terminal without an agent ignores it. A stale
    /// `seq` is dropped like a report of `terminal.report_agent`.
    pub(crate) fn terminal_report_model(&self, p: TerminalReportModel) -> ApiResult {
        let mut inner = lock(&self.inner);
        let entry = terminal_mut(&mut inner, &p.terminal_id)?;
        if entry.agent_seq.is_some_and(|last| p.seq <= last) {
            return Ok(json!({ "accepted": false }));
        }
        entry.agent_seq = Some(p.seq);
        let Some(model) = poimen_protocol::clean_message(&p.model) else {
            return Ok(json!({ "accepted": true }));
        };
        if entry.info.status == TerminalStatus::Exited {
            return Ok(json!({ "accepted": true }));
        }
        let current = if entry.osc.is_some() {
            entry.hook_agent.as_ref()
        } else {
            entry.info.agent.as_ref()
        };
        let Some(current) = current.filter(|a| a.model.as_deref() != Some(model.as_str())) else {
            return Ok(json!({ "accepted": true }));
        };
        let next = Some(AgentInfo {
            model: Some(model),
            ..current.clone()
        });
        if entry.osc.is_some() {
            self.keep_hook_agent(entry, next);
        } else {
            entry.info.agent = next;
            self.publish(agent_event(&p.terminal_id, entry.info.agent.as_ref()));
        }
        // The new `seq` and the model are written.
        entry.agent_persisted = Some(Instant::now());
        self.persist(&inner);
        Ok(json!({ "accepted": true }))
    }
}

/// The least time between two writes of the terminal list for reports that change nothing but
/// `reported_at` (#897).
pub(crate) const REPORT_PERSIST_EVERY: Duration = Duration::from_secs(10);

/// Applies an agent report unless it is stale (`seq` not above the last accepted one). The event
/// is published only when the agent state actually changed.
pub(crate) fn terminal_report_agent(shared: &Shared, p: TerminalReportAgent) -> ApiResult {
    let mut inner = lock(&shared.inner);
    let entry = terminal_mut(&mut inner, &p.terminal_id)?;
    if entry.agent_seq.is_some_and(|last| p.seq <= last) {
        if crate::agent_answer::close_on_stale_dialog(shared, entry, &p, now_millis()) {
            entry.agent_persisted = Some(Instant::now());
            shared.persist(&inner);
        }
        return Ok(json!({ "accepted": false }));
    }
    entry.agent_seq = Some(p.seq);
    if entry.info.status == TerminalStatus::Exited {
        return Ok(json!({ "accepted": true }));
    }
    entry.note_session(&p);
    // Ends the hibernation on a report but `gone`, forgets the account of an ended agent (#1351).
    let came_back = entry.note_status_for_resume(p.status);
    if came_back {
        // The resume (#904) worked or the user came back: the next hibernation may resume again.
        entry.resuming = false;
        shared.publish(Event::TerminalHibernatedChanged {
            terminal_id: p.terminal_id.clone(),
            hibernated: None,
        });
    }
    // The latest notification text: a new one replaces it, `working` clears it, else it stays.
    // A stand-in text (the tool of a permission request) does not replace the text of a
    // notification of the same question: the agent is `blocked` already and has one.
    let previous = if entry.osc.is_some() {
        entry.hook_agent.as_ref()
    } else {
        entry.info.agent.as_ref()
    };
    let keep_text = p.message_fallback
        && previous.is_some_and(|a| a.status == AgentStatus::Blocked && a.message.is_some());
    let (message, message_at) = match p
        .message
        .as_deref()
        .and_then(poimen_protocol::clean_message)
        .filter(|_| !keep_text)
    {
        Some(text) => (Some(text), Some(now_millis())),
        None if p.status == AgentStatus::Working => (None, None),
        None => previous.map_or((None, None), |a| (a.message.clone(), a.message_at)),
    };
    let now_ms = now_millis();
    let question = crate::agent_answer::next_question(
        shared,
        previous,
        &p,
        &mut entry.question_reported_ms,
        entry.last_input_ms,
        now_ms,
    );
    // The time the status last changed stays while the same status is reported again.
    let status_since = match previous {
        Some(a) if a.status == p.status => a.status_since.or(Some(now_ms)),
        _ => Some(now_ms),
    };
    let next = (p.status != AgentStatus::Gone).then(|| AgentInfo {
        status: p.status,
        agent: p.agent.clone(),
        session_id: p.session_id.clone(),
        model: reported_model(previous, &p),
        message: message.clone(),
        message_at,
        reported_at: Some(now_ms),
        status_since,
        // Kept: it counts only while it is after `status_since`.
        seen_at: previous.and_then(|a| a.seen_at),
        question,
        ..Default::default()
    });
    // Everything but `reported_at` decides whether something changed.
    let same_but_time = |a: &Option<AgentInfo>, b: &Option<AgentInfo>| {
        let strip = |x: &Option<AgentInfo>| {
            x.clone().map(|mut i| {
                i.reported_at = None;
                i
            })
        };
        strip(a) == strip(b)
    };
    let unchanged = same_but_time(&previous.cloned(), &next);
    if entry.osc.is_some() {
        // The program reports its own status (OSC 7501): the hook's is kept for when that ends.
        shared.keep_hook_agent(entry, next);
    } else if !unchanged {
        entry.info.agent = next;
        entry.track_status(now_ms);
        shared.publish(agent_event(&p.terminal_id, entry.info.agent.as_ref()));
    } else {
        // Only `reported_at` moves: no event, and the list is written at most every 10 s.
        entry.info.agent = next;
        let now = Instant::now();
        if !came_back
            && entry
                .agent_persisted
                .is_some_and(|at| now.duration_since(at) < REPORT_PERSIST_EVERY)
        {
            return Ok(json!({ "accepted": true }));
        }
    }
    entry.agent_persisted = Some(Instant::now());
    // The status and its `seq` go into the terminal list, so a stale report stays dropped and
    // the status comes back after a restart.
    shared.persist(&inner);
    Ok(json!({ "accepted": true }))
}
