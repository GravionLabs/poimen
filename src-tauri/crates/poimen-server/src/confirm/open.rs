//! Questions an MCP task polls instead of a held call (#1601, ADR 0021): `agent.confirm_open` and
//! `agent.grant_open` ask the app as `agent.confirm` and `agent.grant_request` do but answer at
//! once with the id; `*_take` hands the answer out once (a grant is made then), `*_withdraw` takes
//! the question back from the app. A withdrawal ends no terminal and sends no input.

use poimen_protocol::{
    AgentConfirmOpen, AgentGrantRequest, CONFIRM_WAIT_MS, ConfirmReason, ConfirmResult,
    ConfirmTaken, Event, GrantResult, GrantTaken, QuestionOpened, QuestionRef, QuestionState,
    QuestionWithdrawn,
};
use serde_json::{Value, json};

use super::agent_log::Answer;
use super::questions::{Settled, Taken, Withdrawal};
use super::{ConfirmAsk, grants};
use crate::{ApiResult, Shared, not_found, now_millis};

/// `agent.confirm_open`: shows the question in the app and answers with its id; with no app it
/// answers `no_app` at once and keeps nothing.
pub(super) fn confirm_open(shared: &Shared, p: AgentConfirmOpen) -> ApiResult {
    let ask = p.ask;
    let (caller_name, space_name) =
        shared.names_for_write(&ask.caller_terminal_id, &ask.space_id)?;
    let wait_ms = ask.wait_ms.unwrap_or(CONFIRM_WAIT_MS).min(CONFIRM_WAIT_MS);
    let logged = ask.clone();
    let id = shared.secret_id("confirm");
    let now = now_millis();
    shared.confirms.asks.open(
        &id,
        &ask.caller_terminal_id,
        ConfirmAsk {
            ask: ask.clone(),
            context: p.context,
        },
        now,
        now.saturating_add(wait_ms),
    );
    let sent = shared.publish_to_apps(&Event::AgentConfirmRequested {
        id: id.clone(),
        caller_terminal_id: ask.caller_terminal_id,
        caller_name,
        action: ask.action,
        space_id: ask.space_id,
        space_name,
        terminal_id: ask.terminal_id,
        text: ask.text,
        wait_ms,
    });
    if !sent {
        shared.confirms.asks.remove(&id);
        shared.log_confirmation(&logged, ConfirmReason::NoApp.into());
        return Ok(json!(QuestionOpened {
            pending: None,
            result: Some(ConfirmResult {
                approved: false,
                reason: ConfirmReason::NoApp,
            }),
        }));
    }
    Ok(json!(QuestionOpened::<ConfirmResult> {
        pending: Some(id),
        result: None,
    }))
}

fn reason_of(settled: &Settled<bool>) -> ConfirmResult {
    match settled {
        Settled::Answer(true) => ConfirmResult {
            approved: true,
            reason: ConfirmReason::Approved,
        },
        Settled::Answer(false) => ConfirmResult {
            approved: false,
            reason: ConfirmReason::Declined,
        },
        Settled::Timeout => ConfirmResult {
            approved: false,
            reason: ConfirmReason::Timeout,
        },
    }
}

/// `agent.confirm_take`: `pending`, or the answer once (`answered`, with the question and its
/// context), then `used`; `withdrawn` after a withdrawal. Another terminal's question is
/// `not_found`.
pub(super) fn confirm_take(shared: &Shared, p: &QuestionRef) -> ApiResult {
    let (taken, timed_out) = shared
        .confirms
        .asks
        .take(&p.id, &p.caller_terminal_id, now_millis());
    if timed_out {
        if let Some(c) = shared.confirms.asks.context(&p.id) {
            shared.log_confirmation(&c.ask, ConfirmReason::Timeout.into());
        }
        shared.publish_to_apps(&Event::AgentConfirmResolved { id: p.id.clone() });
    }
    let empty = |state, created_ms, due_ms| ConfirmTaken {
        state,
        created_ms,
        due_ms,
        result: None,
        asked: None,
        context: Value::Null,
    };
    let out = match taken {
        Taken::Unknown => return Err(not_found("confirmation", &p.id)),
        Taken::Pending { created_ms, due_ms } => empty(QuestionState::Pending, created_ms, due_ms),
        Taken::Used { created_ms, due_ms } => empty(QuestionState::Used, created_ms, due_ms),
        Taken::Withdrawn { created_ms, due_ms } => {
            empty(QuestionState::Withdrawn, created_ms, due_ms)
        }
        Taken::Answered {
            settled,
            context,
            created_ms,
            due_ms,
        } => ConfirmTaken {
            state: QuestionState::Answered,
            created_ms,
            due_ms,
            result: Some(reason_of(&settled)),
            asked: Some(context.ask),
            context: context.context,
        },
    };
    Ok(json!(out))
}

fn withdrawn(found: Withdrawal, what: &str, id: &str) -> ApiResult {
    let state = match found {
        Withdrawal::Unknown => return Err(not_found(what, id)),
        Withdrawal::Used => QuestionState::Used,
        Withdrawal::Withdrawn | Withdrawal::WithdrawnOpen => QuestionState::Withdrawn,
    };
    Ok(json!(QuestionWithdrawn { state }))
}

/// `agent.confirm_withdraw`: the question leaves the app and its answer is never handed out.
pub(super) fn confirm_withdraw(shared: &Shared, p: &QuestionRef) -> ApiResult {
    let (found, _) = shared
        .confirms
        .asks
        .withdraw(&p.id, &p.caller_terminal_id, now_millis());
    if found == Withdrawal::WithdrawnOpen {
        if let Some(c) = shared.confirms.asks.context(&p.id) {
            shared.log_confirmation(&c.ask, Answer::Withdrawn);
        }
        shared.publish_to_apps(&Event::AgentConfirmResolved { id: p.id.clone() });
    }
    withdrawn(found, "confirmation", &p.id)
}

/// `agent.grant_open`: `agent.grant_request` that answers at once with the id of the request;
/// with no app it answers `granted: false, no_app` and keeps nothing.
pub(super) fn grant_open(shared: &Shared, p: AgentGrantRequest) -> ApiResult {
    let prepared = grants::prepare(shared, p)?;
    let id = shared.secret_id("grant");
    let now = now_millis();
    shared.confirms.grants.asks.open(
        &id,
        &prepared.ask.lead,
        prepared.ask.clone(),
        now,
        now.saturating_add(prepared.wait_ms),
    );
    if !shared.publish_to_apps(&prepared.requested(&id)) {
        shared.confirms.grants.asks.remove(&id);
        shared.log_grant_request(&prepared.ask, ConfirmReason::NoApp.into(), None);
        return Ok(json!(QuestionOpened {
            pending: None,
            result: Some(GrantResult {
                granted: false,
                reason: ConfirmReason::NoApp,
                grant: None,
            }),
        }));
    }
    Ok(json!(QuestionOpened::<GrantResult> {
        pending: Some(id),
        result: None,
    }))
}

/// `agent.grant_take`: `pending`, or the answer once (`answered`; a yes makes the grant now, so
/// it is never made twice), then `used`.
pub(super) fn grant_take(shared: &Shared, p: &QuestionRef) -> ApiResult {
    let (taken, timed_out) =
        shared
            .confirms
            .grants
            .asks
            .take(&p.id, &p.caller_terminal_id, now_millis());
    if timed_out {
        if let Some(ask) = shared.confirms.grants.asks.context(&p.id) {
            shared.log_grant_request(&ask, ConfirmReason::Timeout.into(), None);
        }
        shared.publish_to_apps(&Event::AgentGrantResolved { id: p.id.clone() });
    }
    let empty = |state, created_ms, due_ms| GrantTaken {
        state,
        created_ms,
        due_ms,
        result: None,
    };
    let out = match taken {
        Taken::Unknown => return Err(not_found("grant request", &p.id)),
        Taken::Pending { created_ms, due_ms } => empty(QuestionState::Pending, created_ms, due_ms),
        Taken::Used { created_ms, due_ms } => empty(QuestionState::Used, created_ms, due_ms),
        Taken::Withdrawn { created_ms, due_ms } => {
            empty(QuestionState::Withdrawn, created_ms, due_ms)
        }
        Taken::Answered {
            settled,
            context,
            created_ms,
            due_ms,
        } => {
            let (outcome, reason) = match settled {
                Settled::Answer(Some(n)) => (Some(n), ConfirmReason::Approved),
                Settled::Answer(None) => (None, ConfirmReason::Declined),
                Settled::Timeout => (None, ConfirmReason::Timeout),
            };
            let approved = outcome.is_some();
            let result = grants::settle(shared, p.id.clone(), &context, outcome, reason);
            // A no and a timeout were logged when they happened; a yes is now that it is applied.
            if approved {
                let made = result.as_ref().ok().and_then(|r| r.grant.as_ref());
                shared.log_grant_request(&context, reason.into(), made);
            }
            let result = result?;
            GrantTaken {
                state: QuestionState::Answered,
                created_ms,
                due_ms,
                result: Some(result),
            }
        }
    };
    Ok(json!(out))
}

/// `agent.grant_withdraw`: the request leaves the app and no grant is made from it.
pub(super) fn grant_withdraw(shared: &Shared, p: &QuestionRef) -> ApiResult {
    let (found, unused) =
        shared
            .confirms
            .grants
            .asks
            .withdraw(&p.id, &p.caller_terminal_id, now_millis());
    // A yes nobody took makes no grant; a no was logged when it was given.
    let line = match (found, unused) {
        (Withdrawal::WithdrawnOpen, _) => Some(Answer::Withdrawn),
        (_, Some(Some(_))) => Some(ConfirmReason::Approved.into()),
        _ => None,
    };
    if let Some(answer) = line
        && let Some(ask) = shared.confirms.grants.asks.context(&p.id)
    {
        shared.log_grant_request(&ask, answer, None);
    }
    if found == Withdrawal::WithdrawnOpen {
        shared.publish_to_apps(&Event::AgentGrantResolved { id: p.id.clone() });
    }
    withdrawn(found, "grant request", &p.id)
}

impl Shared {
    /// Settles the polled questions whose wait ran out (the app's dialogs close) and drops the
    /// old settled ones; run by the sweeper every second.
    pub(crate) fn sweep_questions(&self) {
        let now = now_millis();
        for id in self.confirms.asks.sweep(now).0 {
            if let Some(c) = self.confirms.asks.context(&id) {
                self.log_confirmation(&c.ask, ConfirmReason::Timeout.into());
            }
            self.publish_to_apps(&Event::AgentConfirmResolved { id });
        }
        let (timed_out, unused) = self.confirms.grants.asks.sweep(now);
        for id in timed_out {
            if let Some(ask) = self.confirms.grants.asks.context(&id) {
                self.log_grant_request(&ask, ConfirmReason::Timeout.into(), None);
            }
            self.publish_to_apps(&Event::AgentGrantResolved { id });
        }
        for (ask, answer) in unused {
            if answer.is_some() {
                self.log_grant_request(&ask, ConfirmReason::Approved.into(), None);
            }
        }
    }

    /// Records the questions a shutdown forgets; called before the state directory is sealed.
    pub(crate) fn log_forgotten_questions(&self) {
        self.log_forgotten_worktree_questions();
        for (c, answer) in self.confirms.asks.forget() {
            // An answered one was logged with its answer.
            if answer.is_none() {
                self.log_confirmation(&c.ask, Answer::Withdrawn);
            }
        }
        for (ask, answer) in self.confirms.grants.asks.forget() {
            match answer {
                None => self.log_grant_request(&ask, Answer::Withdrawn, None),
                Some(Some(_)) => {
                    self.log_grant_request(&ask, ConfirmReason::Approved.into(), None);
                }
                Some(None) => {}
            }
        }
    }
}
