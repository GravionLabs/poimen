//! The scoped write grant (ADR 0018, #1211). A lead agent asks once for a plan over several
//! spaces (`agent.grant_request`), the user confirms in the app (`agent.grant_answer`), and
//! `poimen mcp` asks `agent.grant_check` before each write: a covered write needs no dialog, any
//! other write falls back to the per-call confirmation of ADR 0012. Grants end with the duration,
//! the lead's terminal or a revocation; they are written to `server.json` on every change and a
//! restarted server restores those whose lead it adopted (ADR 0018 amendment, #1453). Ended
//! grants are kept as `{id, reason}` for a while, so a lead whose run records a grant the server
//! knows nothing of gets `lost` instead of a dialog nobody answers (#1454).

use std::sync::atomic::Ordering;
use std::time::Duration;

use poimen_protocol::{
    AgentGrantAddWorktreeSpace, AgentGrantAnswer, AgentGrantCheck, AgentGrantRequest,
    AgentGrantRevoke, AgentGrants, AgentStatus, AgentWriteAction, ConfirmReason, ErrorCode, Event,
    GRANT_DEFAULT_SECS, GRANT_MAX_SECS, GRANT_WAIT_MS, GrantEndReason, GrantInfo, GrantResult,
    GrantSpace, GrantVerdict, Request, TerminalStatus,
};
use serde_json::{Value, json};

use crate::store::StoredGrant;
use crate::{ApiResult, Inner, Shared, invalid, lock, not_found, now_millis, parsed};

/// A confirmed grant.
#[derive(Debug, Clone)]
pub(super) struct Grant {
    pub(super) id: String,
    pub(super) lead: String,
    pub(super) spaces: Vec<String>,
    tools: Vec<AgentWriteAction>,
    max_agents: u32,
    /// The user let it cover worktree starts (#1448); never without being asked for it.
    worktrees: bool,
    /// Milliseconds since the epoch.
    expires_at: u64,
}

/// A grant request as it was asked: what the answer may narrow and what a yes makes.
#[derive(Clone)]
pub(super) struct Ask {
    pub(super) lead: String,
    pub(super) spaces: Vec<String>,
    pub(super) tools: Vec<AgentWriteAction>,
    pub(super) max_agents: u32,
    pub(super) worktrees: bool,
    duration_s: u64,
    /// The length of the plan, for the log; the plan itself is not kept.
    pub(super) plan_len: usize,
}

/// The user's yes: all the spaces, the limit and the worktree starts asked for, or less.
#[derive(Clone)]
pub(super) struct Narrowed {
    spaces: Vec<String>,
    max_agents: u32,
    worktrees: bool,
}

/// How long an ended grant is kept past its `expires_at`, so a lead that comes back after the end
/// still learns why (#1454).
const ENDED_KEEP_MS: u64 = GRANT_MAX_SECS * 1000;
/// The most ended grants kept; the oldest go first.
const ENDED_MAX: usize = 64;

/// A grant that ended, and why (#1454).
#[derive(Debug, Clone)]
struct Ended {
    grant: Grant,
    reason: GrantEndReason,
}

impl Ended {
    fn kept_at(&self, now_ms: u64) -> bool {
        self.grant.expires_at.saturating_add(ENDED_KEEP_MS) > now_ms
    }
}

impl From<&Grant> for StoredGrant {
    fn from(g: &Grant) -> Self {
        Self {
            ended: None,
            id: g.id.clone(),
            lead: g.lead.clone(),
            spaces: g.spaces.clone(),
            tools: g.tools.clone(),
            max_agents: g.max_agents,
            worktrees: g.worktrees,
            expires_at: g.expires_at,
        }
    }
}

impl From<&StoredGrant> for Grant {
    fn from(g: &StoredGrant) -> Self {
        Self {
            id: g.id.clone(),
            lead: g.lead.clone(),
            spaces: g.spaces.clone(),
            tools: g.tools.clone(),
            max_agents: g.max_agents,
            worktrees: g.worktrees,
            expires_at: g.expires_at,
        }
    }
}

/// The state of the grants of one server.
#[derive(Default)]
pub(super) struct Grants {
    active: std::sync::Mutex<Vec<Grant>>,
    /// Ended grants, oldest first; at most [`ENDED_MAX`].
    ended: std::sync::Mutex<Vec<Ended>>,
    /// The requests the app has not answered, or whose answer a task has not taken (#1601).
    pub(super) asks: super::questions::Questions<Ask, Option<Narrowed>>,
}

impl Shared {
    /// The active and the ended grants as `server.json` keeps them. Pending requests are never
    /// written.
    pub(crate) fn grants(&self) -> Vec<StoredGrant> {
        let mut all: Vec<StoredGrant> = lock(&self.confirms.grants.active)
            .iter()
            .map(StoredGrant::from)
            .collect();
        all.extend(
            lock(&self.confirms.grants.ended)
                .iter()
                .map(|e| StoredGrant {
                    ended: Some(e.reason),
                    ..StoredGrant::from(&e.grant)
                }),
        );
        all
    }

    /// Keeps `gone` as ended for `reason`; drops ended grants past their keep time and the oldest
    /// over [`ENDED_MAX`]. Whether the list changed.
    fn end_grants(&self, gone: Vec<(Grant, GrantEndReason)>, now_ms: u64) -> bool {
        let mut ended = lock(&self.confirms.grants.ended);
        let before: Vec<String> = ended.iter().map(|e| e.grant.id.clone()).collect();
        for (grant, reason) in gone {
            ended.retain(|e| e.grant.id != grant.id);
            ended.push(Ended { grant, reason });
        }
        ended.retain(|e| e.kept_at(now_ms));
        let over = ended.len().saturating_sub(ENDED_MAX);
        ended.drain(..over);
        ended.len() != before.len() || ended.iter().zip(&before).any(|(e, b)| e.grant.id != *b)
    }

    /// Why the grant `id` ended, while it is kept.
    fn ended_reason(&self, id: &str) -> Option<GrantEndReason> {
        let now = now_millis();
        lock(&self.confirms.grants.ended)
            .iter()
            .find(|e| e.grant.id == id && e.kept_at(now))
            .map(|e| e.reason)
    }

    /// Writes `server.json` after a change of the grants, before the request answers. A failed
    /// write is logged by `persist` and the grants stay as they are; the next change retries.
    fn persist_grants(&self) {
        let inner = lock(&self.inner);
        self.persist(&inner);
    }

    /// Changes the grants a request asked to change and writes them, both under the state lock,
    /// so the change is either in the file `server.shutdown` leaves for the next server or
    /// refused: once that file is written (`stopped`), nothing is changed and the request fails
    /// rather than answer a change the next server would undo. `f` says whether it changed any;
    /// the grants it removed are kept as ended for `reason` (#1454).
    fn change_grants<R>(
        &self,
        reason: GrantEndReason,
        f: impl FnOnce(&mut Vec<Grant>) -> (R, bool),
    ) -> Result<R, (ErrorCode, String)> {
        let inner = lock(&self.inner);
        if self.stopped.load(Ordering::SeqCst) {
            return Err((
                ErrorCode::Internal,
                "the server is shutting down: no grant was changed; ask the next server".into(),
            ));
        }
        let mut active = lock(&self.confirms.grants.active);
        let before = active.clone();
        let (result, changed) = f(&mut active);
        let gone: Vec<(Grant, GrantEndReason)> = before
            .into_iter()
            .filter(|g| !active.iter().any(|a| a.id == g.id))
            .map(|g| (g, reason))
            .collect();
        drop(active);
        for (grant, why) in &gone {
            self.log_grant_end(&inner, grant, why.as_str());
        }
        self.end_grants(gone, now_millis());
        if changed {
            self.persist(&inner);
        }
        drop(inner);
        if changed {
            self.publish_grants();
        }
        Ok(result)
    }

    /// Restores the grants of `server.json` at the start (`Server::bind`, after the adoption): a
    /// grant comes back only when its lead terminal was adopted and runs, it has not expired by
    /// the wall clock and is in the bounds a request could get; spaces that are gone are dropped
    /// from it, and a grant left with none is dropped. Never creates or extends a grant. A grant
    /// whose lead is gone or that expired, and the ended grants of the file, are kept as ended
    /// (#1454); any other grant that is not restored is forgotten, so its lead gets `lost`.
    pub(crate) fn restore_grants(&self, inner: &Inner, stored: Vec<StoredGrant>, now_ms: u64) {
        let (ended, stored): (Vec<StoredGrant>, Vec<StoredGrant>) =
            stored.into_iter().partition(|g| g.ended.is_some());
        let mut gone: Vec<(Grant, GrantEndReason)> = ended
            .iter()
            .filter_map(|g| g.ended.map(|r| (Grant::from(g), r)))
            .collect();
        let leads: Vec<&str> = stored.iter().map(|g| g.lead.as_str()).collect();
        let mut restored = Vec::new();
        for g in &stored {
            let alive = inner
                .terminals
                .iter()
                .any(|t| t.info.id == g.lead && t.info.status != TerminalStatus::Exited);
            let spaces: Vec<String> = g
                .spaces
                .iter()
                .filter(|id| inner.layout.spaces.iter().any(|s| s.id == **id))
                .cloned()
                .collect();
            let why_not = if !alive {
                Some("its lead terminal was not adopted")
            } else if g.expires_at <= now_ms {
                Some("it expired")
            } else if g.expires_at > now_ms.saturating_add(GRANT_MAX_SECS * 1000)
                || g.max_agents == 0
                || g.tools.is_empty()
                || g.tools.contains(&AgentWriteAction::WriteTerminal)
                || leads.iter().filter(|l| **l == g.lead).count() > 1
            {
                Some("it is not a grant this server gives")
            } else if spaces.is_empty() {
                Some("none of its spaces exists")
            } else {
                None
            };
            if let Some(why) = why_not {
                self.log("grants", &format!("grant {} not restored: {why}", g.id));
                let reason = if !alive {
                    Some(GrantEndReason::LeadGone)
                } else if g.expires_at <= now_ms {
                    Some(GrantEndReason::Expired)
                } else {
                    None
                };
                let end = reason.map_or("not_restored", GrantEndReason::as_str);
                self.log_grant_end(inner, &Grant::from(g), end);
                if let Some(reason) = reason {
                    gone.push((Grant::from(g), reason));
                }
                continue;
            }
            restored.push(Grant {
                id: g.id.clone(),
                lead: g.lead.clone(),
                spaces,
                tools: g.tools.clone(),
                max_agents: g.max_agents,
                worktrees: g.worktrees,
                expires_at: g.expires_at,
            });
        }
        if !restored.is_empty() {
            self.log("grants", &format!("restored {} grant(s)", restored.len()));
        }
        *lock(&self.confirms.grants.active) = restored;
        lock(&self.confirms.grants.ended).clear();
        self.end_grants(gone, now_ms);
    }

    /// Whether the terminal exists and still runs.
    fn terminal_alive(&self, id: &str) -> bool {
        lock(&self.inner)
            .terminals
            .iter()
            .any(|t| t.info.id == id && t.info.status != TerminalStatus::Exited)
    }

    /// The agents `lead` started that have not ended (`done`, `error`, `gone`) or exited.
    fn running_agents(&self, lead: &str) -> u32 {
        let inner = lock(&self.inner);
        let n = inner
            .terminals
            .iter()
            .filter(|t| t.info.started_by.as_deref() == Some(lead))
            .filter(|t| t.info.status != TerminalStatus::Exited)
            .filter(|t| {
                t.info.agent.as_ref().is_some_and(|a| {
                    !matches!(
                        a.status,
                        AgentStatus::Done | AgentStatus::Error | AgentStatus::Gone
                    )
                })
            })
            .count();
        u32::try_from(n).unwrap_or(u32::MAX)
    }

    fn terminal_name(&self, id: &str) -> Option<String> {
        lock(&self.inner)
            .terminals
            .iter()
            .find(|t| t.info.id == id)
            .map(|t| t.info.name.clone())
    }

    fn space_of(&self, id: &str) -> Option<GrantSpace> {
        lock(&self.inner)
            .layout
            .spaces
            .iter()
            .find(|s| s.id == id)
            .map(|s| GrantSpace {
                id: s.id.clone(),
                name: s.name.clone(),
                path: Some(s.cwd.clone()).filter(|c| !c.is_empty()),
            })
    }

    fn grant_info(&self, g: &Grant) -> GrantInfo {
        let lead_name = lock(&self.inner)
            .terminals
            .iter()
            .find(|t| t.info.id == g.lead)
            .map_or_else(|| g.lead.clone(), |t| t.info.name.clone());
        GrantInfo {
            id: g.id.clone(),
            lead_terminal_id: g.lead.clone(),
            lead_name,
            spaces: g.spaces.iter().filter_map(|s| self.space_of(s)).collect(),
            tools: g.tools.clone(),
            max_agents: g.max_agents,
            running: self.running_agents(&g.lead),
            worktrees: g.worktrees,
            expires_at: g.expires_at,
        }
    }

    fn grants_snapshot(&self) -> AgentGrants {
        let active = lock(&self.confirms.grants.active).clone();
        AgentGrants {
            grants: active.iter().map(|g| self.grant_info(g)).collect(),
        }
    }

    fn publish_grants(&self) {
        self.publish_to_apps(&Event::AgentGrantsChanged {
            grants: self.grants_snapshot().grants,
        });
    }

    /// Drops the grants that ran out or whose lead terminal is gone; true when it dropped one.
    pub(crate) fn prune_grants(&self) -> bool {
        let now = now_millis();
        let leads: Vec<String> = lock(&self.confirms.grants.active)
            .iter()
            .map(|g| g.lead.clone())
            .collect();
        let alive: Vec<bool> = leads.iter().map(|l| self.terminal_alive(l)).collect();
        let mut active = lock(&self.confirms.grants.active);
        let mut gone = Vec::new();
        active.retain(|g| {
            let lead_alive = leads
                .iter()
                .zip(&alive)
                .any(|(l, alive)| *l == g.lead && *alive);
            let reason = if g.expires_at <= now {
                GrantEndReason::Expired
            } else if !lead_alive {
                GrantEndReason::LeadGone
            } else {
                return true;
            };
            gone.push((g.clone(), reason));
            false
        });
        let dropped = !gone.is_empty();
        drop(active);
        if dropped {
            let inner = lock(&self.inner);
            for (grant, why) in &gone {
                self.log_grant_end(&inner, grant, why.as_str());
            }
        }
        let ended_changed = self.end_grants(gone, now);
        if dropped || ended_changed {
            self.persist_grants();
        }
        if dropped {
            self.publish_grants();
        }
        dropped
    }
}

/// The `agent.grant_*` and `agent.grants` methods.
pub(super) fn dispatch(shared: &Shared, method: &str, req: &Request) -> ApiResult {
    match method {
        "agent.grant_request" => parsed(req).and_then(|p| request(shared, p)),
        "agent.grant_answer" => parsed(req).and_then(|p| answer(shared, p)),
        "agent.grant_open" => parsed(req).and_then(|p| super::open::grant_open(shared, p)),
        "agent.grant_take" => parsed(req).and_then(|p| super::open::grant_take(shared, &p)),
        "agent.grant_withdraw" => parsed(req).and_then(|p| super::open::grant_withdraw(shared, &p)),
        "agent.grant_revoke" => parsed(req).and_then(|p| revoke(shared, p)),
        "agent.grant_check" => parsed(req).map(|p| check(shared, &p)),
        "agent.grant_add_worktree_space" => {
            parsed(req).and_then(|p| add_worktree_space(shared, &p))
        }
        "agent.grants" => {
            shared.prune_grants();
            Ok(json!(shared.grants_snapshot()))
        }
        other => Err((ErrorCode::UnknownMethod, format!("unknown method {other}"))),
    }
}

/// A checked grant request: the question for the app and what a yes makes.
pub(super) struct Prepared {
    pub(super) ask: Ask,
    pub(super) wait_ms: u64,
    lead_name: String,
    plan: String,
    spaces: Vec<GrantSpace>,
}

impl Prepared {
    /// The event that shows the request in the app.
    pub(super) fn requested(&self, id: &str) -> Event {
        Event::AgentGrantRequested {
            id: id.to_owned(),
            lead_terminal_id: self.ask.lead.clone(),
            lead_name: self.lead_name.clone(),
            plan: self.plan.clone(),
            spaces: self.spaces.clone(),
            tools: self.ask.tools.clone(),
            max_agents: self.ask.max_agents,
            worktrees: self.ask.worktrees,
            duration_s: self.ask.duration_s,
            wait_ms: self.wait_ms,
        }
    }
}

/// Checks a grant request; nothing is asked or changed.
pub(super) fn prepare(
    shared: &Shared,
    p: AgentGrantRequest,
) -> Result<Prepared, (ErrorCode, String)> {
    if !shared.terminal_alive(&p.caller_terminal_id) {
        return Err(not_found("terminal", &p.caller_terminal_id));
    }
    let lead_name = shared
        .terminal_name(&p.caller_terminal_id)
        .unwrap_or_else(|| p.caller_terminal_id.clone());
    if p.plan.trim().is_empty() {
        return Err(invalid("`plan` is empty"));
    }
    if p.tools.is_empty() || !p.tools.iter().all(|t| t.grantable()) {
        return Err(invalid(
            "`tools` must name write tools and never write_terminal or create_space: \
             they ask per call",
        ));
    }
    if p.max_agents == 0 {
        return Err(invalid("`max_agents` must be at least 1"));
    }
    let mut ids: Vec<String> = Vec::new();
    for id in &p.spaces {
        if !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    if ids.is_empty() {
        return Err(invalid("`spaces` is empty"));
    }
    let spaces = ids
        .iter()
        .map(|id| shared.space_of(id).ok_or_else(|| not_found("space", id)))
        .collect::<Result<Vec<_>, _>>()?;
    let mut tools = p.tools.clone();
    tools.dedup();
    let duration_s = p
        .duration_s
        .unwrap_or(GRANT_DEFAULT_SECS)
        .clamp(1, GRANT_MAX_SECS);
    let wait_ms = p.wait_ms.unwrap_or(GRANT_WAIT_MS).min(GRANT_WAIT_MS);
    Ok(Prepared {
        ask: Ask {
            lead: p.caller_terminal_id,
            spaces: ids,
            tools,
            max_agents: p.max_agents,
            worktrees: p.worktrees,
            duration_s,
            plan_len: p.plan.chars().count(),
        },
        wait_ms,
        lead_name,
        plan: p.plan,
        spaces,
    })
}

/// `agent.grant_request`: blocks this connection until the user answered, `wait_ms` passed or no
/// app is connected. Never grants by itself; a second request of the lead replaces its grant once
/// confirmed.
fn request(shared: &Shared, p: AgentGrantRequest) -> ApiResult {
    let prepared = prepare(shared, p)?;
    let id = shared.secret_id("grant");
    let now = now_millis();
    let rx = shared.confirms.grants.asks.wait(
        &id,
        &prepared.ask.lead,
        prepared.ask.clone(),
        now,
        now.saturating_add(prepared.wait_ms),
    );
    let sent = shared.publish_to_apps(&prepared.requested(&id));
    let (outcome, reason) = if !sent {
        (None, ConfirmReason::NoApp)
    } else {
        match rx.recv_timeout(Duration::from_millis(prepared.wait_ms)) {
            Ok(Some(n)) => (Some(n), ConfirmReason::Approved),
            Ok(None) => (None, ConfirmReason::Declined),
            Err(_) => (None, ConfirmReason::Timeout),
        }
    };
    let unlogged = shared.confirms.grants.asks.remove(&id);
    if sent {
        shared.publish_to_apps(&Event::AgentGrantResolved { id: id.clone() });
    }
    let result = settle(shared, id, &prepared.ask, outcome, reason);
    let made = result.as_ref().ok().and_then(|r| r.grant.as_ref());
    if unlogged {
        shared.log_grant_request(&prepared.ask, reason.into(), made);
    }
    result.map(|r| json!(r))
}

/// What an answer makes: with a yes the grant (it replaces the lead's grant), else nothing.
pub(super) fn settle(
    shared: &Shared,
    id: String,
    ask: &Ask,
    outcome: Option<Narrowed>,
    reason: ConfirmReason,
) -> Result<GrantResult, (ErrorCode, String)> {
    let Some(n) = outcome else {
        return Ok(GrantResult {
            granted: false,
            reason,
            grant: None,
        });
    };
    let grant = Grant {
        id,
        lead: ask.lead.clone(),
        spaces: n.spaces,
        tools: ask.tools.clone(),
        max_agents: n.max_agents,
        // Both the lead and the user said yes to it: an answer cannot add it (see `answer`).
        worktrees: ask.worktrees && n.worktrees,
        expires_at: now_millis() + ask.duration_s * 1000,
    };
    let info = shared.grant_info(&grant);
    // A grant this one replaces counts as revoked (ADR 0018 amendment, #1448).
    shared.change_grants(GrantEndReason::Revoked, |active| {
        active.retain(|g| g.lead != grant.lead);
        active.push(grant);
        ((), true)
    })?;
    Ok(GrantResult {
        granted: true,
        reason,
        grant: Some(info),
    })
}

/// `agent.grant_answer`: the user's answer. A yes can only narrow what was asked (fewer spaces, a
/// lower limit, no worktree starts); an answer that widens it is `invalid_params` and leaves the
/// request open. A settled id is `not_found`.
fn answer(shared: &Shared, p: AgentGrantAnswer) -> ApiResult {
    let check = |ask: &Ask| -> Result<Option<Narrowed>, (ErrorCode, String)> {
        if !p.approve {
            return Ok(None);
        }
        let spaces = match &p.spaces {
            None => ask.spaces.clone(),
            Some(s) => {
                if s.is_empty() {
                    return Err(invalid("`spaces` is empty: decline instead"));
                }
                if let Some(extra) = s.iter().find(|id| !ask.spaces.contains(id)) {
                    return Err(invalid(format!("space {extra} was not asked for")));
                }
                s.clone()
            }
        };
        let max_agents = p.max_agents.unwrap_or(ask.max_agents);
        if max_agents == 0 || max_agents > ask.max_agents {
            return Err(invalid("`max_agents` can only be lowered, and not to 0"));
        }
        let worktrees = match p.worktrees {
            None => ask.worktrees,
            Some(false) => false,
            Some(true) if ask.worktrees => true,
            Some(true) => {
                return Err(invalid(
                    "`worktrees` was not asked for: an answer can only turn it off",
                ));
            }
        };
        Ok(Some(Narrowed {
            spaces,
            max_agents,
            worktrees,
        }))
    };
    match shared
        .confirms
        .grants
        .asks
        .answer(&p.id, now_millis(), check)
    {
        Ok(polled) => {
            // A task takes the answer later (#1601): the app's dialog is settled now.
            if polled {
                shared.publish_to_apps(&Event::AgentGrantResolved { id: p.id.clone() });
            }
            Ok(json!({ "accepted": true }))
        }
        Err(super::questions::AnswerError::NotFound) => Err(not_found("grant request", &p.id)),
        Err(super::questions::AnswerError::Invalid(e)) => Err(e),
    }
}

/// `agent.grant_revoke`: by id, or the grant of the caller's terminal. Ends no terminal and sends
/// no input: running agents are left alone (ADR 0018).
fn revoke(shared: &Shared, p: AgentGrantRevoke) -> ApiResult {
    if p.id.is_none() && p.caller_terminal_id.is_none() {
        return Err(invalid("`id` or `caller_terminal_id` is required"));
    }
    let removed = shared.change_grants(GrantEndReason::Revoked, |active| {
        let before = active.len();
        match (&p.id, &p.caller_terminal_id) {
            (Some(id), _) => active.retain(|g| g.id != *id),
            (_, lead) => active.retain(|g| Some(&g.lead) != lead.as_ref()),
        }
        let removed = before - active.len();
        (removed, removed > 0)
    })?;
    Ok(json!({ "revoked": removed > 0 }))
}

/// `agent.grant_add_worktree_space` (#1452): adds the space made on a new worktree to the caller's
/// grant, by its id. Refused (`invalid_params`, nothing changed) unless the directory of `space_id`
/// is the top of a linked worktree of the source space's repository and the grant is live, the
/// caller's, has `worktrees` and `start_agent`, and contains the source space. The checks of the
/// grant, the add and its write to `server.json` happen in one `change_grants` (then
/// `agent.grants_changed`), so a grant revoked or pruned in between, or a server that is shutting
/// down, refuses the add and the grant is never re-created.
fn add_worktree_space(shared: &Shared, p: &AgentGrantAddWorktreeSpace) -> ApiResult {
    let refuse = |why: String| Err(invalid(format!("refused: {why}")));
    let dir_of = |id: &str| shared.space_of(id).map(|s| s.path.unwrap_or_default());
    let Some(source) = dir_of(&p.source_space_id) else {
        return Err(not_found("space", &p.source_space_id));
    };
    let Some(target) = dir_of(&p.space_id) else {
        return Err(not_found("space", &p.space_id));
    };
    // git runs outside the grant lock; the directories of spaces do not change.
    if source.is_empty()
        || target.is_empty()
        || !poimen_core::git::is_linked_worktree_of(&target, &source)
    {
        return refuse(format!(
            "space {} is not a linked worktree of the repository of space {}",
            p.space_id, p.source_space_id
        ));
    }
    // `change_grants` holds the state lock, so whether the lead runs is read first; a lead that is
    // gone refuses inside, after the shutdown check.
    let alive = shared.terminal_alive(&p.caller_terminal_id);
    let now = now_millis();
    let mut widened = None;
    // An add removes no grant, so the end reason is never used.
    let added = shared.change_grants(GrantEndReason::Revoked, |active| {
        let Some(g) = active.iter_mut().find(|g| {
            alive && g.id == p.grant && g.lead == p.caller_terminal_id && g.expires_at > now
        }) else {
            return (
                Err(format!("no live grant {} of this terminal", p.grant)),
                false,
            );
        };
        if !g.worktrees || !g.tools.contains(&AgentWriteAction::StartAgent) {
            let why = format!("grant {} does not cover worktree starts", p.grant);
            return (Err(why), false);
        }
        if !g.spaces.contains(&p.source_space_id) {
            let why = format!("space {} is not in grant {}", p.source_space_id, p.grant);
            return (Err(why), false);
        }
        if g.spaces.contains(&p.space_id) {
            return (Ok(()), false);
        }
        g.spaces.push(p.space_id.clone());
        widened = Some(g.clone());
        (Ok(()), true)
    })?;
    if let Some(grant) = &widened {
        shared.log_grant_space_added(grant, &p.space_id);
    }
    match added {
        Ok(()) => Ok(json!({ "added": true })),
        Err(why) => refuse(why),
    }
}

/// `agent.grant_check`: `covered` when a live grant of the caller covers the write, `refused`
/// when one does but the limit of parallel agents is reached. Else, for the `grant` the caller's
/// lead run records (#1454): `ended` when it ended for a known reason, `lost` when the server
/// knows nothing of it (neither active, of any lead, nor ended); without one
/// `needs_confirmation`. The recorded id only ever turns a question into a refusal.
fn check(shared: &Shared, p: &AgentGrantCheck) -> Value {
    shared.prune_grants();
    let found = lock(&shared.confirms.grants.active)
        .iter()
        .find(|g| {
            g.lead == p.caller_terminal_id
                // A stored grant of an earlier version may list `create_space`: it stays restored
                // for its other tools and never covers that one.
                && p.action.grantable()
                && g.tools.contains(&p.action)
                && g.spaces.contains(&p.space_id)
                // A worktree start reaches a new directory: only a grant the user let cover
                // worktree starts covers it, and only as a `start_agent` (#1452).
                && (!p.worktree || (g.worktrees && p.action == AgentWriteAction::StartAgent))
        })
        .cloned();
    let verdict = match found {
        None => match p.grant.as_deref().filter(|g| !g.is_empty()) {
            None => GrantVerdict::NeedsConfirmation,
            Some(id)
                if lock(&shared.confirms.grants.active)
                    .iter()
                    .any(|g| g.id == id) =>
            {
                GrantVerdict::NeedsConfirmation
            }
            Some(id) => match shared.ended_reason(id) {
                Some(reason) => GrantVerdict::Ended {
                    grant: id.to_owned(),
                    reason,
                },
                None => GrantVerdict::Lost {
                    grant: id.to_owned(),
                },
            },
        },
        Some(g) => {
            let running = shared.running_agents(&g.lead);
            if p.action == AgentWriteAction::StartAgent && running >= g.max_agents {
                GrantVerdict::Refused {
                    reason: format!(
                        "refused: the grant allows {} agents at once and {running} are running; \
                         wait for one to finish",
                        g.max_agents
                    ),
                }
            } else {
                GrantVerdict::Covered { grant: g.id }
            }
        }
    };
    json!(verdict)
}
