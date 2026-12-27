//! `agents.log` next to `server.json`: one JSON object per line for every write an agent reported,
//! every confirmation, every grant request and every end of a grant. A line holds ids, space
//! names and the length of a text, never a prompt, a command, a plan or a terminal name.

use std::sync::Mutex;

use poimen_protocol::files::{AGENT_LOG, utc, utc_now};
use poimen_protocol::{
    AgentConfirm, AgentWorktreeRuleAsk, AgentWriteAction, AgentWriteNotice, ConfirmReason,
    GrantInfo, WriteAllowance,
};
use serde_json::{Value, json};

use super::grants::{Ask, Grant};
use crate::{Inner, Shared, lock, log};

/// One line at a time: two appends at once could mix, or rotate away a full log twice.
static APPEND: Mutex<()> = Mutex::new(());

/// How a question ended.
#[derive(Debug, Clone, Copy)]
pub(super) enum Answer {
    Reason(ConfirmReason),
    /// Taken back before an answer, by the task that asked or by the server's shutdown.
    Withdrawn,
}

impl From<ConfirmReason> for Answer {
    fn from(reason: ConfirmReason) -> Self {
        Self::Reason(reason)
    }
}

impl Answer {
    fn json(self) -> Value {
        match self {
            Self::Reason(r) => json!(r),
            Self::Withdrawn => json!("withdrawn"),
        }
    }
}

/// `{id, name}`; the name is null once the space is gone.
fn space(inner: &Inner, id: &str) -> Value {
    let found = inner.layout.spaces.iter().find(|s| s.id == id);
    json!({ "id": id, "name": found.map(|s| &s.name) })
}

fn spaces(inner: &Inner, ids: &[String]) -> Vec<Value> {
    ids.iter().map(|id| space(inner, id)).collect()
}

impl Shared {
    /// Appends `line` with the time. A line that cannot be written is dropped.
    fn agent_log(&self, mut line: Value) {
        line["time"] = json!(utc_now());
        let _one = lock(&APPEND);
        log::append(
            &self.state_file.with_file_name(AGENT_LOG),
            &line.to_string(),
        );
    }

    pub(super) fn log_write(&self, p: &AgentWriteNotice) {
        let space = space(&lock(&self.inner), &p.space_id);
        let (allowed_by, grant) = match &p.allowed_by {
            Some(WriteAllowance::OwnSpace) => ("own_space", None),
            Some(WriteAllowance::OwnTerminal) => ("own_terminal", None),
            Some(WriteAllowance::Dialog) => ("dialog", None),
            Some(WriteAllowance::Grant { id }) => ("grant", Some(id)),
            Some(WriteAllowance::WorktreeRule) => ("worktree_rule", None),
            Some(WriteAllowance::CrossSpaceSetting) => ("cross_space_setting", None),
            Some(WriteAllowance::Unknown) | None => ("unknown", None),
        };
        let mut line = json!({
            "event": "write",
            "action": p.action,
            "caller": p.caller_terminal_id,
            "space": space,
            "terminal": p.terminal_id,
            "allowed_by": allowed_by,
            "text_len": p.text.chars().count(),
        });
        if let Some(grant) = grant {
            line["grant"] = json!(grant);
        }
        self.agent_log(line);
    }

    fn log_question(
        &self,
        question: &str,
        action: AgentWriteAction,
        (caller, space_id, terminal): (&str, &str, Option<&str>),
        text: &str,
        answer: Answer,
    ) {
        let space = space(&lock(&self.inner), space_id);
        self.agent_log(json!({
            "event": "confirmation",
            "question": question,
            "action": action,
            "caller": caller,
            "space": space,
            "terminal": terminal,
            "answer": answer.json(),
            "text_len": text.chars().count(),
        }));
    }

    pub(super) fn log_confirmation(&self, p: &AgentConfirm, answer: Answer) {
        let who = (
            p.caller_terminal_id.as_str(),
            p.space_id.as_str(),
            p.terminal_id.as_deref(),
        );
        self.log_question("write", p.action, who, &p.text, answer);
    }

    /// The question whether worktree starts need one at all (ADR 0026).
    pub(super) fn log_worktree_question(&self, p: &AgentWorktreeRuleAsk, reason: ConfirmReason) {
        let who = (p.caller_terminal_id.as_str(), p.space_id.as_str(), None);
        let action = AgentWriteAction::StartAgent;
        self.log_question("worktree_rule", action, who, &p.text, reason.into());
    }

    /// `spaces` are those asked for; `granted` is what the answer made, null for none.
    pub(super) fn log_grant_request(&self, ask: &Ask, answer: Answer, made: Option<&GrantInfo>) {
        let asked = spaces(&lock(&self.inner), &ask.spaces);
        let granted = made.map(|g| {
            let spaces: Vec<Value> = g
                .spaces
                .iter()
                .map(|s| json!({ "id": s.id, "name": s.name }))
                .collect();
            json!({
                "id": g.id,
                "spaces": spaces,
                "tools": g.tools,
                "max_agents": g.max_agents,
                "worktrees": g.worktrees,
                "ends": utc(g.expires_at / 1000),
            })
        });
        self.agent_log(json!({
            "event": "grant_request",
            "caller": ask.lead,
            "spaces": asked,
            "tools": ask.tools,
            "max_agents": ask.max_agents,
            "worktrees": ask.worktrees,
            "plan_len": ask.plan_len,
            "answer": answer.json(),
            "granted": granted,
        }));
    }

    /// Takes the state the caller has locked: a restore ends grants under that lock.
    pub(super) fn log_grant_end(&self, inner: &Inner, grant: &Grant, reason: &str) {
        self.agent_log(json!({
            "event": "grant_end",
            "grant": grant.id,
            "caller": grant.lead,
            "spaces": spaces(inner, &grant.spaces),
            "reason": reason,
        }));
    }

    pub(super) fn log_grant_space_added(&self, grant: &Grant, space_id: &str) {
        let space = space(&lock(&self.inner), space_id);
        self.agent_log(json!({
            "event": "grant_space_added",
            "grant": grant.id,
            "caller": grant.lead,
            "space": space,
        }));
    }
}
