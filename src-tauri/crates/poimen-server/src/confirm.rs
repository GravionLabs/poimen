//! Confirmations of an agent's writes into another space (ADR 0012, #615): `agent.confirm` asks
//! the apps connected to the server and waits for `agent.confirm_answer`, and `agent.write_notice`
//! tells them what an agent wrote. The server relays and records (`agents.log`); `poimen mcp`
//! decides when to ask.

use std::time::Duration;

use poimen_protocol::{
    AgentConfirm, AgentConfirmAnswer, AgentWriteNotice, CONFIRM_WAIT_MS, ClientKind, ConfirmReason,
    ConfirmResult, ErrorCode, Event,
};
use serde_json::{Value, json};

use crate::{ApiResult, Shared, lock, not_found, now_millis, parsed};

mod agent_log;
mod grants;
mod open;
mod questions;
mod worktree_rule;

/// A confirmation as it was asked, and what the asker runs with its answer (#1601).
#[derive(Clone)]
struct ConfirmAsk {
    ask: AgentConfirm,
    context: Value,
}

/// The `agent.confirm` questions (#615): the answer of the app goes to the waiting call, or is
/// kept with a used mark for the MCP task that polls it (#1601); and the scoped write grants
/// (ADR 0018, #1211).
#[derive(Default)]
pub(crate) struct Confirms {
    asks: questions::Questions<ConfirmAsk, bool>,
    grants: grants::Grants,
    rules: worktree_rule::Rules,
}

/// Whether `method` is one of this module's.
pub(crate) fn handles(method: &str) -> bool {
    matches!(
        method,
        "agent.confirm"
            | "agent.confirm_answer"
            | "agent.confirm_open"
            | "agent.confirm_take"
            | "agent.confirm_withdraw"
            | "agent.write_notice"
            | "agent.grants"
    ) || method.starts_with("agent.grant_")
        || method.starts_with("agent.worktree_")
}

/// `agent.confirm*`, `agent.write_notice` and the grant methods.
pub(crate) fn dispatch(shared: &Shared, request: &poimen_protocol::Request) -> ApiResult {
    match request.method.as_str() {
        "agent.confirm" => agent_confirm(shared, parsed(request)?),
        "agent.confirm_answer" => agent_confirm_answer(shared, parsed(request)?),
        "agent.confirm_open" => open::confirm_open(shared, parsed(request)?),
        "agent.confirm_take" => open::confirm_take(shared, &parsed(request)?),
        "agent.confirm_withdraw" => open::confirm_withdraw(shared, &parsed(request)?),
        "agent.write_notice" => agent_write_notice(shared, parsed(request)?),
        other if other.starts_with("agent.worktree_") => {
            worktree_rule::dispatch(shared, other, request)
        }
        other => grants::dispatch(shared, other, request),
    }
}

impl Shared {
    /// Sends the event to the subscriptions that said they are an app and show confirmations; false when there is none.
    pub(crate) fn publish_to_apps(&self, event: &Event) -> bool {
        let mut sent = false;
        lock(&self.subscribers).retain(|s| {
            if s.kind != ClientKind::App || !s.confirms {
                return true;
            }
            let alive = s.tx.send(event.clone()).is_ok();
            // A full queue takes nothing more: that app is about to be removed (#2528).
            sent |= alive && !s.tx.is_full();
            alive
        });
        sent
    }

    /// `(terminal name, space name)` of a terminal and a space, or `not_found`.
    fn names_for_write(
        &self,
        caller: &str,
        space_id: &str,
    ) -> Result<(String, String), (ErrorCode, String)> {
        let inner = lock(&self.inner);
        let terminal = inner
            .terminals
            .iter()
            .find(|t| t.info.id == caller)
            .ok_or_else(|| not_found("terminal", caller))?;
        let space = inner
            .layout
            .spaces
            .iter()
            .find(|s| s.id == space_id)
            .ok_or_else(|| not_found("space", space_id))?;
        Ok((terminal.info.name.clone(), space.name.clone()))
    }
}

/// `agent.confirm`: blocks this connection until the user answered, `wait_ms` passed or no app is
/// connected. Never approves by itself.
pub(crate) fn agent_confirm(shared: &Shared, p: AgentConfirm) -> ApiResult {
    let (caller_name, space_name) = shared.names_for_write(&p.caller_terminal_id, &p.space_id)?;
    let wait_ms = p.wait_ms.unwrap_or(CONFIRM_WAIT_MS).min(CONFIRM_WAIT_MS);
    let id = shared.secret_id("confirm");
    let now = now_millis();
    let rx = shared.confirms.asks.wait(
        &id,
        &p.caller_terminal_id,
        ConfirmAsk {
            ask: p.clone(),
            context: Value::Null,
        },
        now,
        now.saturating_add(wait_ms),
    );
    let asked = p.clone();
    let sent = shared.publish_to_apps(&Event::AgentConfirmRequested {
        id: id.clone(),
        caller_terminal_id: p.caller_terminal_id,
        caller_name,
        action: p.action,
        space_id: p.space_id,
        space_name,
        terminal_id: p.terminal_id,
        text: p.text,
        wait_ms,
    });
    let result = if !sent {
        ConfirmResult {
            approved: false,
            reason: ConfirmReason::NoApp,
        }
    } else {
        match rx.recv_timeout(Duration::from_millis(wait_ms)) {
            Ok(true) => ConfirmResult {
                approved: true,
                reason: ConfirmReason::Approved,
            },
            Ok(false) => ConfirmResult {
                approved: false,
                reason: ConfirmReason::Declined,
            },
            Err(_) => ConfirmResult {
                approved: false,
                reason: ConfirmReason::Timeout,
            },
        }
    };
    if shared.confirms.asks.remove(&id) {
        shared.log_confirmation(&asked, result.reason.into());
    }
    if sent {
        shared.publish_to_apps(&Event::AgentConfirmResolved { id });
    }
    Ok(json!(result))
}

/// `agent.confirm_answer`: the user's answer; an id that is settled already is `not_found`. The
/// answer of a question an MCP task polls is kept until the task takes it (#1601).
pub(crate) fn agent_confirm_answer(shared: &Shared, p: AgentConfirmAnswer) -> ApiResult {
    let mut asked = None;
    match shared.confirms.asks.answer::<()>(&p.id, now_millis(), |c| {
        asked = Some(c.ask.clone());
        Ok(p.approve)
    }) {
        Ok(polled) => {
            if polled {
                // A held call logs its own result.
                if let Some(asked) = &asked {
                    let reason = if p.approve {
                        ConfirmReason::Approved
                    } else {
                        ConfirmReason::Declined
                    };
                    shared.log_confirmation(asked, reason.into());
                }
                shared.publish_to_apps(&Event::AgentConfirmResolved { id: p.id });
            }
            Ok(json!({ "accepted": true }))
        }
        Err(_) => Err(not_found("confirmation", &p.id)),
    }
}

/// `agent.write_notice`: records what an agent wrote and tells the apps.
pub(crate) fn agent_write_notice(shared: &Shared, p: AgentWriteNotice) -> ApiResult {
    // Before the lookup: the write happened, also when its caller or space is gone by now.
    shared.log_write(&p);
    let (caller_name, space_name) = shared.names_for_write(&p.caller_terminal_id, &p.space_id)?;
    let delivered = shared.publish_to_apps(&Event::AgentWrote {
        caller_terminal_id: p.caller_terminal_id,
        caller_name,
        action: p.action,
        space_id: p.space_id,
        space_name,
        terminal_id: p.terminal_id,
        text: p.text,
        confirmed: p.confirmed,
        repository: p.repository,
    });
    Ok(json!({ "delivered": delivered }))
}
