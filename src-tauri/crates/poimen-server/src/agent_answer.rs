//! `agent.answer` (#1989, ADR 0037): the open question of a blocked agent and its answer. A hook
//! reports the question with its choices (`claude.rs`, `question_of`); the server gives it an id
//! and keeps it while the agent stays `blocked`. An answer names that id and one of its choices,
//! and the server types the one key that selects it: a digit for a choice of the agent's own menu,
//! `1` or Esc for a permission request. The text of a choice is never typed, so no choice can
//! become a shell command, a slash command or other keys. The key is typed only while the screen
//! shows the dialog of the question (`claude::dialog`): a lost report of a queued dialog would
//! leave the question on another one (#2060).

use poimen_protocol::{
    ALLOW_ONCE, AgentAnswer, AgentAnswerResult, AgentInfo, AgentQuestion, AnswerRefusal, DENY,
    QuestionKind, ReportedQuestion, TerminalReportAgent,
};

use super::*;
use crate::agent_prompt::unsent_input;
use crate::device_allow::Role;

/// The question of a report's next agent state: none unless `blocked`. A reported question keeps
/// the id of the open one when it asks the same; a `blocked` report without one (a notification)
/// keeps the open question. A different question while the agent stays `blocked` is open only
/// when input came after the last reported one, which then was answered at the terminal. Without
/// such input the harness may queue its dialogs (Claude Code reports each queued permission
/// request at once) and the screen may still show the earlier one: no question is open then, so
/// a key cannot answer a dialog the user never saw. A question that fails [`valid_question`] is
/// never open either. `reported` is when the blocked agent last reported a dialog: a question
/// or a permission request without one (`message_fallback`).
pub(crate) fn next_question(
    shared: &Shared,
    previous: Option<&AgentInfo>,
    p: &TerminalReportAgent,
    reported: &mut Option<u64>,
    last_input_ms: Option<u64>,
    now_ms: u64,
) -> Option<AgentQuestion> {
    let open = previous
        .filter(|a| a.status == AgentStatus::Blocked)
        .map(|a| a.question.as_ref());
    if p.status != AgentStatus::Blocked || open.is_none() {
        *reported = None;
    }
    if p.status != AgentStatus::Blocked {
        return None;
    }
    let open = open.flatten();
    let Some(asked) = &p.question else {
        // A permission request without a question (ExitPlanMode, a multi-part question) is a
        // dialog too: a question after it needs input first.
        if p.message_fallback {
            *reported = Some(now_ms);
        }
        return open.cloned();
    };
    if open.is_some_and(|q| q.asked == *asked) {
        return open.cloned();
    }
    // After a restart only the open question tells when the last one came.
    let earlier = reported.replace(now_ms).or(open.map(|q| q.asked_at));
    // Strictly after: input in the same millisecond may have come before the question.
    let answered_at_terminal =
        earlier.is_none_or(|at| last_input_ms.is_some_and(|input| input > at));
    (answered_at_terminal && valid_question(asked)).then(|| AgentQuestion {
        id: shared.secret_id("q"),
        asked: asked.clone(),
        asked_at: now_ms,
    })
}

/// A stale `blocked` report of a dialog (a question or a permission request without one) still
/// counts: hooks of queued dialogs run at once and may arrive out of `seq` order, so the open
/// question may name a later dialog than the one on screen. It closes the open question and
/// marks a dialog as reported, so the next question needs input first. True when the agent
/// changed.
pub(crate) fn close_on_stale_dialog(
    shared: &Shared,
    entry: &mut TerminalEntry,
    p: &TerminalReportAgent,
    now_ms: u64,
) -> bool {
    if p.status != AgentStatus::Blocked || (p.question.is_none() && !p.message_fallback) {
        return false;
    }
    let hook = entry.osc.is_some();
    let current = if hook {
        entry.hook_agent.as_ref()
    } else {
        entry.info.agent.as_ref()
    };
    let Some(mut next) = current
        .filter(|a| a.status == AgentStatus::Blocked)
        .cloned()
    else {
        return false;
    };
    entry.question_reported_ms = Some(now_ms);
    if next.question.take().is_none() {
        return false;
    }
    if hook {
        shared.keep_hook_agent(entry, Some(next));
    } else {
        entry.info.agent = Some(next);
        shared.publish(agent_event(&p.terminal_id, entry.info.agent.as_ref()));
    }
    true
}

/// Whether the server may offer a reported question: its text and labels are clean (no control
/// or format characters, no runs of whitespace, not longer than a message), a question offers
/// 2 to 4 distinct choices and a permission request exactly [`ALLOW_ONCE`] and [`DENY`]. The
/// hook checks the same; a report over the socket need not come from it.
pub(crate) fn valid_question(q: &ReportedQuestion) -> bool {
    let clean = |s: &str| {
        !s.chars().any(crate::agent_prompt::is_format)
            && poimen_protocol::clean_message(s).as_deref() == Some(s)
    };
    let choices_fit = match q.kind {
        QuestionKind::Question => {
            let distinct = q.choices.iter().collect::<std::collections::HashSet<_>>();
            (2..=4).contains(&q.choices.len()) && distinct.len() == q.choices.len()
        }
        QuestionKind::Permission => q.choices == [ALLOW_ONCE, DENY],
    };
    choices_fit && clean(&q.text) && q.choices.iter().all(|c| clean(c))
}

/// `agent.answer`: `invalid_params` for a choice with control or format characters, `not_allowed`
/// for a permission request from a device without `allow_approvals`, `{answered: false, refused}`
/// for a question that is not open, a terminal that had input since it was asked or a screen
/// that does not show its dialog (which closes it, #2060), and `invalid_params` for a choice the
/// question does not offer; all of them without writing.
/// Otherwise the key of the choice is written and the question is closed: one answer each.
pub(super) fn agent_answer(shared: &Shared, role: &Role, p: AgentAnswer) -> ApiResult {
    if p.choice
        .chars()
        .any(|c| c.is_control() || crate::agent_prompt::is_format(c))
    {
        return Err(invalid(
            "the choice must not contain control or format characters",
        ));
    }
    let refused = |why| {
        Ok(json!(AgentAnswerResult {
            answered: false,
            refused: Some(why),
        }))
    };
    let (writer, key) = {
        let mut inner = lock(&shared.inner);
        let entry = terminal_mut(&mut inner, &p.terminal_id)?;
        if entry.info.hibernated.is_some() {
            return refused(AnswerRefusal::NoAgent);
        }
        let Some(agent) = entry
            .info
            .agent
            .as_ref()
            .filter(|a| a.status != AgentStatus::Gone)
        else {
            return refused(AnswerRefusal::NoAgent);
        };
        let open = agent
            .question
            .as_ref()
            .filter(|q| agent.status == AgentStatus::Blocked && q.id == p.question_id);
        let Some(question) = open else {
            return refused(AnswerRefusal::Stale);
        };
        if question.asked.kind == QuestionKind::Permission && !may_approve(shared, role) {
            return Err((
                ErrorCode::NotAllowed,
                "this device may not answer permission requests (allow_approvals is off)".into(),
            ));
        }
        let key = key_for(question, &p.choice)
            .ok_or_else(|| invalid(format!("{:?} is not a choice of the question", p.choice)))?;
        // Input after the question: the user may have answered it or moved its menu, and the
        // screen may show another dialog than the one the question names.
        if unsent_input(entry, question.asked_at) {
            return refused(AnswerRefusal::Draft);
        }
        // A lost report of a queued dialog is invisible (#2060): the screen must show the dialog
        // the question names, else the question is closed.
        let (rows, cols) = entry.stream.screen_text();
        if !crate::claude::dialog::dialog_shows(&rows, cols, question) {
            if let Some(agent) = entry.info.agent.as_mut() {
                agent.question = None;
            }
            shared.publish(agent_event(&p.terminal_id, entry.info.agent.as_ref()));
            shared.persist(&inner);
            return refused(AnswerRefusal::Stale);
        }
        let writer = input::running_host(entry, &p.terminal_id)?.writer();
        entry.last_input_ms = Some(now_millis());
        entry.last_typed_ms = entry.last_input_ms;
        if let Some(agent) = entry.info.agent.as_mut() {
            agent.question = None;
        }
        shared.publish(agent_event(&p.terminal_id, entry.info.agent.as_ref()));
        shared.persist(&inner);
        (writer, key)
    };
    // The write may block on a full PTY; do it outside the global lock.
    writer.write(key).map_err(|e| (ErrorCode::Internal, e))?;
    Ok(json!(AgentAnswerResult {
        answered: true,
        refused: None,
    }))
}

/// Whether the connection may approve a permission request: the local socket always, a device
/// only with `allow_approvals` on (off by default).
fn may_approve(shared: &Shared, role: &Role) -> bool {
    match role {
        Role::Local => true,
        Role::Sandbox { .. } => false,
        Role::Device { device_id } => shared.devices.allows_approvals(device_id),
    }
}

/// The key that selects `choice` of `question`, `None` when it offers no such choice. Claude
/// Code's menus (checked with 2.1.348): a digit selects that entry and submits it, entry 1 of a
/// permission dialog allows the call once, Esc denies it.
pub(crate) fn key_for(question: &AgentQuestion, choice: &str) -> Option<&'static [u8]> {
    const DIGITS: [&[u8]; 4] = [b"1", b"2", b"3", b"4"];
    let index = question.asked.choices.iter().position(|c| c == choice)?;
    match question.asked.kind {
        QuestionKind::Question => DIGITS.get(index).copied(),
        QuestionKind::Permission => match choice {
            ALLOW_ONCE => Some(b"1"),
            DENY => Some(b"\x1b"),
            _ => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use poimen_protocol::{AgentQuestion, QuestionKind, ReportedQuestion};

    use super::key_for;

    fn question(kind: QuestionKind, choices: &[&str]) -> AgentQuestion {
        AgentQuestion {
            id: "q1".into(),
            asked: ReportedQuestion {
                kind,
                text: "?".into(),
                choices: choices.iter().map(|c| (*c).to_owned()).collect(),
            },
            asked_at: 1,
        }
    }

    #[test]
    fn a_choice_of_the_agent_is_its_digit_and_never_its_text() {
        let q = question(QuestionKind::Question, &["Red", "/clear", "!rm -rf ~"]);
        assert_eq!(key_for(&q, "Red"), Some(&b"1"[..]));
        assert_eq!(key_for(&q, "/clear"), Some(&b"2"[..]));
        assert_eq!(key_for(&q, "!rm -rf ~"), Some(&b"3"[..]));
        assert_eq!(key_for(&q, "Blue"), None);
        assert_eq!(key_for(&q, "red"), None);
    }

    #[test]
    fn a_permission_takes_allow_once_and_deny_only() {
        let q = question(QuestionKind::Permission, &["allow once", "deny"]);
        assert_eq!(key_for(&q, "allow once"), Some(&b"1"[..]));
        assert_eq!(key_for(&q, "deny"), Some(&b"\x1b"[..]));
        assert_eq!(key_for(&q, "allow always"), None);
    }
}
