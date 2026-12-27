//! The worktree start rule (ADR 0026, #1554). With the user's setting on, `poimen mcp` starts an
//! agent on a new worktree without a question. The server holds what makes that safe: it asks the
//! first question once (`agent.worktree_rule_ask`) and saves the answer in the user config, counts
//! the agents of one starting terminal and its workers' workers against the limit
//! (`agent.worktree_register`) and knows which terminals a caller may prompt and stop as its own
//! (`agent.worktree_owned`). The workers are kept in `worktree-workers.json` beside
//! `server.json`, so a restarted server keeps both.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use poimen_core::worktree_rule::{self, WorktreeRuleSetting};
use poimen_protocol::{
    AgentStatus, AgentWorktreeOwned, AgentWorktreeRegister, AgentWorktreeRule,
    AgentWorktreeRuleAnswer, AgentWorktreeRuleAsk, CONFIRM_WAIT_MS, ConfirmReason, ErrorCode,
    Event, Request, TerminalStatus, WorktreeRuleState, WorktreeStartMode, worktree_limit_refusal,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::agent_log;
use crate::{ApiResult, Shared, invalid, lock, not_found, parsed};

const FILE: &str = "worktree-workers.json";

/// A terminal counted against the limit of `root`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Worker {
    terminal: String,
    /// The terminal whose agent started it.
    starter: String,
    /// The terminal that started the chain: its limit counts this one.
    root: String,
    /// Started by the rule: `starter` prompts and stops it without a question.
    owned: bool,
    /// Counts against the limit; a shell of `start_shell` (ADR 0034) does not.
    #[serde(default = "counted")]
    counted: bool,
}

fn counted() -> bool {
    true
}

/// An open question; the answer is `(allow, limit)`.
type Answer = Sender<(bool, Option<u32>)>;

#[derive(Default)]
pub(super) struct Rules {
    asks: Mutex<HashMap<String, Answer>>,
    /// The questions `agents.log` has no line of yet.
    unlogged: Mutex<HashMap<String, AgentWorktreeRuleAsk>>,
    /// One question at a time: a second first start waits and reads the saved answer.
    gate: Mutex<()>,
    /// `None` until the file was read.
    workers: Mutex<Option<Vec<Worker>>>,
}

/// The root of the chain `terminal` belongs to: itself when nobody counts it.
fn root_of(workers: &[Worker], terminal: &str) -> String {
    workers
        .iter()
        .find(|w| w.terminal == terminal)
        .map_or_else(|| terminal.to_owned(), |w| w.root.clone())
}

impl Shared {
    /// Records the worktree rule questions a shutdown forgets.
    pub(super) fn log_forgotten_worktree_questions(&self) {
        let forgotten = std::mem::take(&mut *lock(&self.confirms.rules.unlogged));
        for ask in forgotten.values() {
            self.log_worktree_question(ask, agent_log::Answer::Withdrawn);
        }
    }

    fn workers_file(&self) -> PathBuf {
        self.state_file.with_file_name(FILE)
    }

    /// Runs `f` on the workers whose terminal the server still holds (with the `started_by` they
    /// were registered with), and writes the list when it changed. A file that does not read is
    /// no worker: their starters are asked again.
    fn with_workers<R>(&self, f: impl FnOnce(&mut Vec<Worker>) -> R) -> R {
        let mut held = lock(&self.confirms.rules.workers);
        let workers = held.get_or_insert_with(|| {
            std::fs::read(self.workers_file())
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default()
        });
        let before = workers.clone();
        {
            let inner = lock(&self.inner);
            workers.retain(|w| {
                inner.terminals.iter().any(|t| {
                    t.info.id == w.terminal && t.info.started_by.as_deref() == Some(&w.starter)
                })
            });
        }
        let result = f(workers);
        if *workers != before {
            let file = self.workers_file();
            let tmp = file.with_extension("json.tmp");
            let written = crate::sealed::writing(&file).and_then(|_writing| {
                serde_json::to_vec(workers)
                    .map_err(std::io::Error::from)
                    .and_then(|b| std::fs::write(&tmp, b))
                    .and_then(|()| std::fs::rename(&tmp, &file))
            });
            if let Err(e) = written {
                self.log("worktree-rule", &format!("workers not written: {e}"));
            }
        }
        result
    }

    /// The agents counted against `root` that still run: not exited, and an agent that is at work
    /// or has not reported yet (a start under way, or a harness that never reports).
    fn running_workers(&self, workers: &[Worker], root: &str) -> u32 {
        let inner = lock(&self.inner);
        let n = inner
            .terminals
            .iter()
            .filter(|t| {
                workers
                    .iter()
                    .any(|w| w.counted && w.root == root && w.terminal == t.info.id)
            })
            .filter(|t| t.info.status != TerminalStatus::Exited)
            .filter(|t| match &t.info.agent {
                Some(a) => !matches!(
                    a.status,
                    AgentStatus::Done | AgentStatus::Error | AgentStatus::Gone
                ),
                // No agent now: one that was there has ended.
                None => t.last_agent.is_none() && t.info.status_history.is_empty(),
            })
            .count();
        u32::try_from(n).unwrap_or(u32::MAX)
    }

    /// The setting; without a home nothing can be saved, so every start asks.
    fn worktree_setting(&self) -> WorktreeRuleSetting {
        match self.home.as_deref() {
            Some(home) => worktree_rule::load(home),
            None => WorktreeRuleSetting {
                mode: WorktreeStartMode::Ask,
                ..Default::default()
            },
        }
    }

    fn rule_state(&self, caller: &str) -> WorktreeRuleState {
        let setting = self.worktree_setting();
        let running = self.with_workers(|w| self.running_workers(w, &root_of(w, caller)));
        WorktreeRuleState {
            mode: setting.mode,
            limit: setting.limit,
            running,
            cross_space: setting.cross_space,
        }
    }
}

/// The `agent.worktree_*` methods.
pub(super) fn dispatch(shared: &Shared, method: &str, req: &Request) -> ApiResult {
    match method {
        "agent.worktree_rule" => {
            parsed(req).map(|p: AgentWorktreeRule| json!(shared.rule_state(&p.caller_terminal_id)))
        }
        "agent.worktree_rule_ask" => parsed(req).and_then(|p| ask(shared, p)),
        "agent.worktree_rule_answer" => parsed(req).and_then(|p| answer(shared, p)),
        "agent.worktree_register" => parsed(req).and_then(|p| register(shared, p)),
        "agent.worktree_owned" => parsed(req).map(|p| owned(shared, &p)),
        other => Err((ErrorCode::UnknownMethod, format!("unknown method {other}"))),
    }
}

/// `agent.worktree_rule_ask`: while the setting is not chosen, asks the connected app and blocks
/// until it answered or `wait_ms` passed. A yes saves `allow` and the limit, a no or no answer
/// saves `ask`, so the question never comes again by itself. Without an app nobody was asked and
/// nothing is saved.
fn ask(shared: &Shared, p: AgentWorktreeRuleAsk) -> ApiResult {
    let (caller_name, space_name) = shared.names_for_write(&p.caller_terminal_id, &p.space_id)?;
    let repository = lock(&shared.inner)
        .layout
        .spaces
        .iter()
        .find(|s| s.id == p.space_id)
        .map(|s| s.cwd.clone())
        .unwrap_or_default();
    let _gate = lock(&shared.confirms.rules.gate);
    let setting = shared.worktree_setting();
    if setting.mode != WorktreeStartMode::Unset {
        return Ok(json!(shared.rule_state(&p.caller_terminal_id)));
    }
    let Some(home) = shared.home.as_deref() else {
        return Ok(json!(shared.rule_state(&p.caller_terminal_id)));
    };
    let wait_ms = p.wait_ms.unwrap_or(CONFIRM_WAIT_MS).min(CONFIRM_WAIT_MS);
    let id = shared.secret_id("worktree-rule");
    let (tx, rx) = mpsc::channel();
    lock(&shared.confirms.rules.asks).insert(id.clone(), tx);
    lock(&shared.confirms.rules.unlogged).insert(id.clone(), p.clone());
    let sent = shared.publish_to_apps(&Event::AgentWorktreeRuleRequested {
        id: id.clone(),
        caller_terminal_id: p.caller_terminal_id.clone(),
        caller_name,
        space_name,
        repository,
        text: p.text.clone(),
        limit: setting.limit,
        wait_ms,
    });
    let answered = sent.then(|| rx.recv_timeout(Duration::from_millis(wait_ms)));
    let reason = match &answered {
        None => ConfirmReason::NoApp,
        Some(Ok((true, _))) => ConfirmReason::Approved,
        Some(Ok((false, _))) => ConfirmReason::Declined,
        Some(Err(_)) => ConfirmReason::Timeout,
    };
    // A shutdown under way may have recorded it.
    if lock(&shared.confirms.rules.unlogged).remove(&id).is_some() {
        shared.log_worktree_question(&p, reason.into());
    }
    let outcome = answered.map(|a| a.unwrap_or((false, None)));
    lock(&shared.confirms.rules.asks).remove(&id);
    if sent {
        shared.publish_to_apps(&Event::AgentWorktreeRuleResolved { id });
    }
    if let Some((allow, limit)) = outcome {
        worktree_rule::save(home, Some(allow), limit.filter(|_| allow), None).map_err(|e| {
            (
                ErrorCode::Internal,
                format!("the answer was not saved: {e}"),
            )
        })?;
    }
    Ok(json!(shared.rule_state(&p.caller_terminal_id)))
}

/// `agent.worktree_rule_answer`: the user's answer; a limit of 0 leaves the question open, a
/// settled id is `not_found`.
fn answer(shared: &Shared, p: AgentWorktreeRuleAnswer) -> ApiResult {
    if p.limit == Some(0) {
        return Err(invalid("`limit` must be at least 1"));
    }
    match lock(&shared.confirms.rules.asks).remove(&p.id) {
        Some(tx) => {
            let _ = tx.send((p.allow, p.limit));
            Ok(json!({ "accepted": true }))
        }
        None => Err(not_found("worktree rule request", &p.id)),
    }
}

/// `agent.worktree_register`: counts the terminal against the limit of the caller's chain. With
/// `by_rule` it is refused unless the setting allows it and the limit has room, checked and added
/// under one lock, so two starts at once cannot both take the last place.
fn register(shared: &Shared, p: AgentWorktreeRegister) -> ApiResult {
    let started_by_caller = lock(&shared.inner).terminals.iter().any(|t| {
        t.info.id == p.terminal_id && t.info.started_by.as_deref() == Some(&p.caller_terminal_id)
    });
    if !started_by_caller {
        return Err(invalid(format!(
            "terminal {} was not started by terminal {}",
            p.terminal_id, p.caller_terminal_id
        )));
    }
    let setting = shared.worktree_setting();
    if p.by_rule && p.cross_space && !setting.cross_space {
        return Err(invalid(
            "refused: the setting agents.crossSpaceStarts does not allow starts in other spaces \
             without asking",
        ));
    }
    if p.by_rule && !p.cross_space && setting.mode != WorktreeStartMode::Allow {
        return Err(invalid(
            "refused: the setting does not allow worktree starts without asking",
        ));
    }
    shared.with_workers(|workers| {
        let in_chain = workers.iter().any(|w| w.terminal == p.caller_terminal_id);
        if !p.by_rule && !in_chain {
            return Ok(json!({ "counted": false }));
        }
        let root = root_of(workers, &p.caller_terminal_id);
        workers.retain(|w| w.terminal != p.terminal_id);
        if p.by_rule && !p.uncounted {
            let running = shared.running_workers(workers, &root);
            if running >= setting.limit {
                return Err(invalid(worktree_limit_refusal(setting.limit, running)));
            }
        }
        workers.push(Worker {
            terminal: p.terminal_id.clone(),
            starter: p.caller_terminal_id.clone(),
            root,
            owned: p.by_rule,
            counted: !p.uncounted,
        });
        Ok(json!({ "counted": true }))
    })
}

/// `agent.worktree_owned`: whether the caller started the terminal by the rule.
fn owned(shared: &Shared, p: &AgentWorktreeOwned) -> serde_json::Value {
    let owned = shared.with_workers(|workers| {
        workers
            .iter()
            .any(|w| w.owned && w.terminal == p.terminal_id && w.starter == p.caller_terminal_id)
    });
    json!({ "owned": owned })
}
