//! Hibernation and the status history of a terminal.

use serde::{Deserialize, Serialize};

use crate::AgentStatus;

/// A hibernated agent: what a resume needs (ADR 0014). Set by the server's sweeper before it
/// types the harness's exit input, kept when the hook reports the agent `gone`, cleared by a
/// resume or by any other agent report (the user came back).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hibernated {
    /// Which agent (the harness id, e.g. `claude`).
    pub agent: String,
    pub session_id: String,
    /// When the server hibernated it, milliseconds since the epoch.
    pub since: u64,
}

/// A child record of a terminal: what a program reported with OSC 7501 and an `id` (a
/// `/`-separated path such as `run/issue-12`, #684). Everything but `id` and `status` is optional.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChildRecord {
    pub id: String,
    pub status: AgentStatus,
    /// The reporting program; the nearest ancestor's when the record names none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// Most status changes a terminal keeps.
pub const MAX_STATUS_HISTORY: usize = 20;

/// One change of the agent status of a terminal (#1153).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusChange {
    /// Milliseconds since the epoch.
    pub at: u64,
    pub status: AgentStatus,
    /// `osc7501` or the hook kind; absent for `gone`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// The agent of a terminal.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentInfo {
    pub status: AgentStatus,
    /// Which agent, e.g. `claude`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    /// The model id of the main agent, as its hooks last reported it (#1396); absent when no
    /// hook said (Copilot CLI, Gemini CLI, a program with OSC 7501 only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The latest notification text of the agent (see [`clean_message`]); cleared when the agent
    /// turns `working` again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// When `message` was accepted, milliseconds since the epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_at: Option<u64>,
    /// Progress of the program, 0 to 100 (OSC 7501 `progress`, #682).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<u8>,
    /// Why the agent is blocked: `permission`, `question` or `auth` (OSC 7501 `kind`, #682).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// `warning` for a `done` that wants a look (OSC 7501 `tone`, #1152); only with `done`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<String>,
    /// The program's own title (OSC 7501 `title`, #682), plain text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// When the last accepted `terminal.report_agent` came in, milliseconds since the epoch,
    /// also when the status did not change (#897).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reported_at: Option<u64>,
    /// When `status` last changed, milliseconds since the epoch (#897).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_since: Option<u64>,
    /// When the server marked the agent silent, milliseconds since the epoch: `working` without a
    /// report for `agents.silentAfter` minutes (#898). Set only by the server's sweeper, cleared
    /// by the next report; never present for another status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub silent_since: Option<u64>,
    /// When a client acknowledged the status (`terminal.mark_seen`, #1369), milliseconds since
    /// the epoch. The status counts as seen while this is after `status_since`, so a later
    /// status change needs no reset. The agent board keeps a `done` agent in its Done lane until
    /// then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen_at: Option<u64>,
    /// The question the `blocked` agent waits on, with the choices `agent.answer` accepts
    /// (#1989); only while `blocked`, and only when the harness reported its choices.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<AgentQuestion>,
}

/// An open question of an agent (#1989, ADR 0037): `agent.answer` takes one of `choices` for
/// this `id` while it is open, once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentQuestion {
    /// Given by the server, unguessable; a new question gets a new one.
    pub id: String,
    #[serde(flatten)]
    pub asked: ReportedQuestion,
    /// When the server took the question, milliseconds since the epoch.
    pub asked_at: u64,
}

/// A question as a hook reports it (`question` of `terminal.report_agent`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportedQuestion {
    pub kind: QuestionKind,
    pub text: String,
    /// The labels in the harness's order; the first is choice 1 of its menu.
    pub choices: Vec<String>,
}

/// What a question asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionKind {
    /// The agent asks the user to choose (Claude Code `AskUserQuestion`).
    Question,
    /// A permission request: the choices are [`ALLOW_ONCE`] and [`DENY`], and a device needs
    /// `allow_approvals` to answer it.
    Permission,
}

/// The choice of a permission request that allows the call once.
pub const ALLOW_ONCE: &str = "allow once";
/// The choice of a permission request that denies the call.
pub const DENY: &str = "deny";

/// `terminal.mark_seen` (#1369): a client acknowledges the status of the agent of a terminal, so
/// a `done` agent leaves the Done lane of the agent board (`AgentInfo.seen_at`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalMarkSeen {
    pub terminal_id: String,
}

/// Params of `terminal.report_model` (#1396): the agent of the terminal now runs `model` (Claude
/// Code `PostModelSwitch`). A separate method, not a flag of `terminal.report_agent`: a server
/// that does not know it answers `unknown_method` and the hook ignores that, where a flag it
/// does not know would apply a stand-in status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalReportModel {
    pub terminal_id: String,
    /// The `seq` of `terminal.report_agent`: one counter per reporter, a stale one is dropped.
    pub seq: u64,
    pub model: String,
}

/// Params of `terminal.report_agent`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalReportAgent {
    pub terminal_id: String,
    /// Increases with every report of a reporter (e.g. nanoseconds since the epoch); a report
    /// whose `seq` is not above the last accepted one is dropped.
    pub seq: u64,
    pub status: AgentStatus,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    /// The model id of the agent (#1396); optional. A report without one keeps the model of the
    /// same session, a new session id without one clears it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Notification text of the agent; optional.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// `message` is a stand-in (a permission request's tool): a `blocked` agent keeps its text.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub message_fallback: bool,
    /// The question of a `blocked` agent with its choices (#1989); optional.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<ReportedQuestion>,
}

impl crate::Terminal {
    /// The kind of the hook agent in the terminal (#1314): `None` for a shell, also one whose
    /// only status is a program's own report (OSC 7501).
    pub fn hook_agent_kind(&self) -> Option<&str> {
        let kind = match self.agent_source.as_deref() {
            Some("osc7501") => self.hook_agent.as_deref(),
            _ => self.agent.as_ref().and_then(|a| a.agent.as_deref()),
        };
        kind.filter(|k| !k.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Terminal;

    #[test]
    fn status_history_is_additive() {
        let t: Terminal = serde_json::from_value(json!({
            "id":"t1","space_id":"s1","name":"x","cwd":"/","status":"running",
            "cols":80,"rows":24,
            "agent_source":"osc7501",
            "status_history":[{"at":5,"status":"done","source":"osc7501","message":"m"},{"at":6,"status":"gone"}]
        })).unwrap();
        assert_eq!(t.agent_source.as_deref(), Some("osc7501"));
        assert_eq!(t.status_history.len(), 2);
        assert_eq!(t.status_history[1].source, None);
        let v = serde_json::to_value(&t).unwrap();
        assert_eq!(v["status_history"][0]["message"], "m");
    }

    #[test]
    fn hook_agent_is_additive_and_tells_a_hook_agent_from_a_program_status() {
        let terminal = |extra: serde_json::Value| -> Terminal {
            let mut v = json!({
                "id":"t1","space_id":"s1","name":"x","cwd":"/","status":"running",
                "cols":80,"rows":24
            });
            v.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            serde_json::from_value(v).unwrap()
        };
        let program = json!({"status":"working","agent":"deliver"});
        let shell = terminal(json!({"agent": program, "agent_source":"osc7501"}));
        assert_eq!(shell.hook_agent, None);
        assert_eq!(shell.hook_agent_kind(), None);
        let behind =
            terminal(json!({"agent": program, "agent_source":"osc7501", "hook_agent":"claude"}));
        assert_eq!(behind.hook_agent_kind(), Some("claude"));
        assert_eq!(
            serde_json::to_value(&behind).unwrap()["hook_agent"],
            "claude"
        );
        let hooks = terminal(json!({
            "agent": {"status":"idle","agent":"copilot"}, "agent_source":"copilot"
        }));
        assert_eq!(hooks.hook_agent_kind(), Some("copilot"));
        // A server before `agent_source`: its agent is the hooks'.
        let old = terminal(json!({"agent": {"status":"idle","agent":"claude"}}));
        assert_eq!(old.hook_agent_kind(), Some("claude"));
        assert_eq!(terminal(json!({})).hook_agent_kind(), None);
    }

    #[test]
    fn a_question_has_the_documented_shape_and_is_additive() {
        use crate::{AgentInfo, AgentQuestion, QuestionKind, ReportedQuestion};
        let info = AgentInfo {
            question: Some(AgentQuestion {
                id: "q1".into(),
                asked: ReportedQuestion {
                    kind: QuestionKind::Permission,
                    text: "Bash: ls".into(),
                    choices: vec![crate::ALLOW_ONCE.into(), crate::DENY.into()],
                },
                asked_at: 5,
            }),
            ..Default::default()
        };
        let v = serde_json::to_value(&info).unwrap();
        assert_eq!(
            v["question"],
            json!({"id":"q1","kind":"permission","text":"Bash: ls",
                   "choices":["allow once","deny"],"asked_at":5})
        );
        assert_eq!(serde_json::from_value::<AgentInfo>(v).unwrap(), info);
        let old: AgentInfo = serde_json::from_value(json!({"status":"blocked"})).unwrap();
        assert_eq!(old.question, None);
    }
}
