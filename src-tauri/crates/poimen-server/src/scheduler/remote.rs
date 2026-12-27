//! Script schedules of remote machines (#1359, ADR 0020 "Remote machines"): the local server
//! holds the schedule of a script on a machine and the app starts its runs there. The server
//! cannot read the file, so the app registers the triggers it read with the trusted hash. At a
//! due time nothing starts here: the due time becomes `pending_ms` and goes to the apps as
//! `schedule.due`. The first `schedule.claim` takes it, and the claim is on disk before the app
//! hears that it won, so a due time is started once. `schedule.started` and `schedule.ended`
//! from the claiming app set the run and the last result. While no app claims, the due time
//! stays pending: a newer one replaces it (several missed give one run), and one older than the
//! grace time is skipped and recorded. Pause, switch, overlap and runs per day hold as for local
//! scripts (#1597). A claim whose end nobody reports is given up after [`CLAIM_LIMIT_MS`].

use std::collections::BTreeMap;
use std::sync::Arc;

use poimen_core::schedules::{GRACE_MS, Schedules, Timing};
use poimen_core::script_trust::{TrustedScripts, machine_root, trusted_scripts};
use poimen_protocol::{
    ClientKind, ErrorCode, Event, ScheduleClaim, ScheduleClaimed, ScheduleEnded, ScheduleInfo,
    ScheduleKind, ScheduleOutcome, ScheduleRegister, ScheduleRun, ScheduleStarted,
    ScheduleUnregister, ScheduleUnregistered,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::alerts::Alerts;
use super::script_runs::outcome_of;
use super::scripts::{self, ScriptRegistration, StoredTrigger};
use super::{DAY_MS, KEEP_RUNS, configured};
use crate::{ApiResult, Inner, Shared, lock};

/// Machine, root and path.
pub(crate) type RemoteKey = (String, String, String);
/// The registrations of machines' scripts.
pub(crate) type Remote = BTreeMap<RemoteKey, ScriptRegistration>;

/// How often a due time that stays pending is sent to the apps again.
const ANNOUNCE_EVERY_MS: u64 = 60_000;
const MISSED: &str = "no app started it within 12 hours";
/// A claim this old is lost: the runner ends a script long before, and a longer limit would
/// still refuse the next due time of a daily schedule.
const CLAIM_LIMIT_MS: u64 = 12 * 60 * 60 * 1000;
const LOST: &str = "the earlier run did not report its end";

/// The due time an app claimed (`server.json`), until it reports the end or the claim is lost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Claim {
    /// Not guessable: only the claiming app reports the run.
    pub(crate) id: String,
    pub(crate) due_ms: u64,
    pub(crate) claimed_ms: u64,
    /// The run's terminal on the machine, once the app reported the start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) terminal_id: Option<String>,
}

/// When the pending due times were last sent, and the newest app subscription then.
#[derive(Debug, Default)]
pub(crate) struct Announced {
    at_ms: Option<u64>,
    subscriber: u64,
}

pub(crate) fn key_of(reg: &ScriptRegistration) -> RemoteKey {
    let machine = reg.machine.clone().unwrap_or_default();
    (machine, reg.root.clone(), reg.path.clone())
}

/// An absolute path of any system: the machine's may not be this one's.
fn absolute_anywhere(root: &str) -> bool {
    let b = root.as_bytes();
    root.starts_with('/')
        || root.starts_with("\\\\")
        || (b.len() >= 3
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && matches!(b[2], b'/' | b'\\'))
}

fn checked(machine: Option<&str>, root: &str, path: &str) -> Result<RemoteKey, String> {
    let machine = machine.map(str::trim).unwrap_or_default();
    if machine.is_empty() {
        return Err("machine must not be empty".into());
    }
    if !absolute_anywhere(root) {
        return Err("root must be an absolute directory".into());
    }
    let path = scripts::checked_path(path)?;
    Ok((machine.to_owned(), root.to_owned(), path))
}

/// `schedule.register` with `machine`: keeps the registration with the triggers the app read.
pub(super) fn register(shared: &Shared, params: ScheduleRegister) -> ApiResult {
    let invalid = |e: String| (ErrorCode::InvalidParams, e);
    let key = checked(params.machine.as_deref(), &params.root, &params.path).map_err(invalid)?;
    let sha256 = scripts::checked_hash(&params.sha256).map_err(invalid)?;
    if params.triggers.is_empty() {
        return Err(invalid("a script of a machine needs its triggers".into()));
    }
    let triggers = (params.triggers.iter().enumerate())
        .map(|(i, t)| {
            let value = json!({"schedule": t.schedule, "timezone": t.timezone});
            let t = scripts::trigger(i, &value);
            t.timing.map(|_| StoredTrigger {
                cron: t.cron,
                timezone: t.timezone,
            })
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(invalid)?;
    let now = shared.clock_ms();
    let mut inner = lock(&shared.inner);
    let before = inner.schedules.remote.get(&key).cloned();
    if before
        .as_ref()
        .is_some_and(|r| r.sha256 == sha256 && r.triggers == triggers)
    {
        return Ok(json!({}));
    }
    // New content or triggers count from now; runs, last result, switch and a claim stay (a
    // claimed run still keeps the next one from overlapping).
    let kept = before.clone().unwrap_or_default();
    let (machine, root, path) = key.clone();
    let reg = ScriptRegistration {
        machine: Some(machine),
        root,
        path,
        sha256,
        handled_ms: now,
        triggers,
        pending_ms: None,
        ..kept
    };
    inner.schedules.remote.insert(key.clone(), reg);
    if !shared.persist(&inner) {
        match before {
            Some(old) => inner.schedules.remote.insert(key, old),
            None => inner.schedules.remote.remove(&key),
        };
        return Err(not_written());
    }
    Ok(json!({}))
}

/// `schedule.unregister` with `machine`.
pub(super) fn unregister(shared: &Shared, params: ScheduleUnregister) -> ApiResult {
    let key = checked(params.machine.as_deref(), &params.root, &params.path)
        .map_err(|e| (ErrorCode::InvalidParams, e))?;
    let mut inner = lock(&shared.inner);
    let Some(old) = inner.schedules.remote.remove(&key) else {
        return Ok(json!(ScheduleUnregistered { removed: false }));
    };
    if !shared.persist(&inner) {
        inner.schedules.remote.insert(key, old);
        return Err(not_written());
    }
    Ok(json!(ScheduleUnregistered { removed: true }))
}

fn not_written() -> (ErrorCode, String) {
    (
        ErrorCode::Internal,
        "server.json could not be written".into(),
    )
}

impl ScriptRegistration {
    /// The root as `trustedScripts` and `triggers.disabledScripts` know it: `<machine>::<root>`.
    fn trust_root(&self) -> String {
        machine_root(self.machine.as_deref().unwrap_or_default(), &self.root)
    }

    /// Why a due time starts nothing: the hash is not trusted with the schedule consent.
    fn untrusted(&self, trusted: &TrustedScripts) -> Option<String> {
        let stored = trusted
            .get(&self.trust_root())
            .and_then(|files| files.get(&self.path));
        match stored {
            Some(s) if s.sha256 == self.sha256 && s.schedule => None,
            Some(s) if s.sha256 == self.sha256 => Some(
                "the script is trusted for manual runs only; its schedule waits for consent".into(),
            ),
            _ => Some("the script is not trusted with this content; it waits for trust".into()),
        }
    }

    fn timings(&self) -> Vec<Timing> {
        (self.triggers.iter())
            .filter_map(|t| Timing::parse(&t.cron, &t.timezone).ok())
            .collect()
    }

    /// Gives up a claim that is [`CLAIM_LIMIT_MS`] old and ends its started run as failed;
    /// `true` when it did. A claim from the future (the clock went back) counts as young.
    fn give_up_lost(&mut self, alerts: &mut Alerts, now: u64) -> bool {
        let lost = |c: &mut Claim| now.saturating_sub(c.claimed_ms) >= CLAIM_LIMIT_MS;
        let Some(claim) = self.claim.take_if(lost) else {
            return false;
        };
        if let Some(run) = (self.runs.iter_mut()).find(|r| {
            Some(&r.terminal_id) == claim.terminal_id.as_ref()
                && r.outcome == ScheduleOutcome::Running
        }) {
            run.outcome = ScheduleOutcome::Failed;
            run.ended_ms = Some(now);
        }
        self.record(alerts, ScheduleOutcome::Failed, now, Some(LOST.to_owned()));
        true
    }

    /// The starts of the last 24 hours, a claimed run that has not reported its start included.
    fn starts_today(&self, now: u64) -> usize {
        let day = now.saturating_sub(DAY_MS);
        let claimed = self.claim.as_ref().is_some_and(|c| c.terminal_id.is_none());
        self.runs.iter().filter(|r| r.started_ms > day).count() + usize::from(claimed)
    }

    /// Why the due time cannot be started now, also at its claim.
    fn refused(&self, config: &Schedules, now: u64, untrusted: Option<String>) -> Option<String> {
        if config.paused {
            Some("paused".into())
        } else if let Some(reason) = untrusted {
            Some(reason)
        } else if self.claim.is_some() || self.running() {
            Some("the last run is still running".into())
        } else if self.starts_today(now) >= config.max_runs_per_day as usize {
            Some("the limit of runs per day is reached".into())
        } else {
            None
        }
    }

    /// Looks at the due times at `now`; `true` when a due time became pending.
    fn decide_remote(
        &mut self,
        config: &Schedules,
        now: u64,
        untrusted: Option<String>,
        alerts: &mut Alerts,
        changed: &mut bool,
    ) -> bool {
        let enabled = config.script_enabled(&self.trust_root(), &self.path);
        if self.off == enabled {
            // Switched off or on: what was due meanwhile is not caught up.
            self.off = !enabled;
            if enabled {
                self.handled_ms = self.handled_ms.max(now);
            } else {
                self.pending_ms = None;
            }
            *changed = true;
        }
        if self.off {
            return false;
        }
        if let Some(pending) = self.pending_ms {
            let reason = if config.paused {
                Some("paused")
            } else {
                (now > pending + GRACE_MS).then_some(MISSED)
            };
            if let Some(reason) = reason {
                self.pending_ms = None;
                self.skipped(alerts, now, reason);
                *changed = true;
            }
        }
        let timings = self.timings();
        let oldest = now.saturating_sub(GRACE_MS + 1).max(self.handled_ms);
        let Some(newest) = timings
            .iter()
            .filter_map(|t| t.latest_between(oldest, now))
            .max()
        else {
            // Nothing within the grace time; was something missed before it?
            let missed = timings
                .iter()
                .any(|t| t.next_after(self.handled_ms).is_some_and(|t| t <= now));
            if oldest > self.handled_ms && missed {
                self.handled_ms = oldest;
                let reason = if config.paused {
                    "paused"
                } else {
                    "missed by more than 12 hours"
                };
                self.skipped(alerts, now, reason);
                *changed = true;
            }
            return false;
        };
        self.handled_ms = newest;
        *changed = true;
        if let Some(reason) = self.refused(config, now, untrusted) {
            self.pending_ms = None;
            self.skipped(alerts, now, &reason);
            return false;
        }
        // A newer due time replaces an unclaimed one: several missed give one run.
        self.pending_ms = Some(newest);
        true
    }

    fn due_event(&self) -> Option<Event> {
        Some(Event::ScheduleDue {
            machine: self.machine.clone()?,
            root: self.root.clone(),
            path: self.path.clone(),
            sha256: self.sha256.clone(),
            due_ms: self.pending_ms?,
        })
    }
}

impl Shared {
    /// Gives up the lost claims before a request of an app looks at one, so it does not matter
    /// whether the sweep saw the limit pass first.
    fn give_up_lost_claims(&self, inner: &mut Inner, now: u64) {
        let state = &mut inner.schedules;
        let mut changed = false;
        for reg in state.remote.values_mut() {
            changed |= reg.give_up_lost(&mut state.alerts, now);
        }
        if changed && !self.persist(inner) {
            self.log("scheduler", "server.json could not be written");
        }
    }

    /// The id of the newest subscription of an app; 0 without one.
    fn newest_app(&self) -> u64 {
        (lock(&self.subscribers).iter())
            .filter(|s| s.kind == ClientKind::App)
            .map(|s| s.id)
            .max()
            .unwrap_or(0)
    }

    fn publish_to_app_kind(&self, events: &[Event]) {
        lock(&self.subscribers).retain(|s| {
            s.kind != ClientKind::App || events.iter().all(|e| s.tx.send(e.clone()).is_ok())
        });
    }

    /// The remote part of a sweep at `now`: new due times become pending, and the pending ones
    /// go to the apps when one became pending, an app subscribed since the last time, or a
    /// minute passed.
    pub(super) fn sweep_remote(self: &Arc<Self>, config: &Schedules, now: u64) {
        if lock(&self.inner).schedules.remote.is_empty() {
            return;
        }
        let trusted = self
            .home
            .as_deref()
            .map(trusted_scripts)
            .unwrap_or_default();
        let newest_app = self.newest_app();
        let events: Vec<Event> = {
            let mut guard = lock(&self.inner);
            let inner = &mut *guard;
            if inner.schedules.halted {
                return;
            }
            let state = &mut inner.schedules;
            let (mut changed, mut fresh) = (false, false);
            for reg in state.remote.values_mut() {
                if self.clock_went_back(reg.handled_ms, now, || reg.key()) {
                    reg.handled_ms = now;
                    // A due time only the wrong clock reached: it is due when the clock gets there.
                    reg.pending_ms = reg.pending_ms.filter(|&due| due <= now);
                    // Its age counts from now: a lost claim would be young for as long.
                    if let Some(claim) = &mut reg.claim {
                        claim.claimed_ms = claim.claimed_ms.min(now);
                    }
                    changed = true;
                }
                // Before the due times, also while switched off or paused.
                changed |= reg.give_up_lost(&mut state.alerts, now);
                let untrusted = reg.untrusted(&trusted);
                fresh |= reg.decide_remote(config, now, untrusted, &mut state.alerts, &mut changed);
            }
            let announced = &mut state.announced;
            let again = fresh
                || newest_app > announced.subscriber
                || announced
                    .at_ms
                    .is_none_or(|at| now >= at + ANNOUNCE_EVERY_MS);
            let events = if again {
                state
                    .remote
                    .values()
                    .filter_map(ScriptRegistration::due_event)
                    .collect()
            } else {
                Vec::new()
            };
            if !events.is_empty() {
                state.announced = Announced {
                    at_ms: Some(now),
                    subscriber: newest_app,
                };
            }
            // A pending due time that is not on disk is only sent again after a restart; the
            // claim is what makes a start happen once.
            if changed && !self.persist(inner) {
                self.log("scheduler", "server.json could not be written");
            }
            events
        };
        self.publish_to_app_kind(&events);
    }
}

/// The schedules of `schedule.list` of the machines' scripts: one per trigger.
pub(super) fn infos(
    remote: &Remote,
    config: &Schedules,
    trusted: &TrustedScripts,
    now: u64,
) -> Vec<ScheduleInfo> {
    let mut out = Vec::new();
    for reg in remote.values() {
        let enabled = config.script_enabled(&reg.trust_root(), &reg.path);
        let reason = reg.untrusted(trusted);
        let after = reg.handled_ms.max(now);
        let first = out.len();
        for trigger in &reg.triggers {
            let next_ms = match Timing::parse(&trigger.cron, &trigger.timezone) {
                Ok(timing) if enabled && !config.paused && reason.is_none() => {
                    timing.next_after(after)
                }
                _ => None,
            };
            out.push(ScheduleInfo {
                key: format!("{}|{}|{}", reg.key(), trigger.cron, trigger.timezone),
                kind: ScheduleKind::Script,
                cron: trigger.cron.clone(),
                timezone: trigger.timezone.clone(),
                dir: reg.root.clone(),
                mode: reg.path.clone(),
                root: Some(reg.root.clone()),
                path: Some(reg.path.clone()),
                machine: reg.machine.clone(),
                enabled,
                reason: reason.clone(),
                next_ms,
                last: reg.last.clone(),
                pending_ms: reg.pending_ms,
                ..ScheduleInfo::default()
            });
        }
        // The runs belong to the script: listed once.
        if let Some(entry) = out.get_mut(first) {
            entry.runs = reg.runs.clone();
        }
    }
    out
}

fn refuse(reason: &str) -> ApiResult {
    Ok(json!(ScheduleClaimed {
        reason: Some(reason.to_owned()),
        ..ScheduleClaimed::default()
    }))
}

/// `schedule.claim`: the first app to claim a pending due time starts it.
pub(super) fn claim(shared: &Shared, params: ScheduleClaim) -> ApiResult {
    let key = (params.machine, params.root, params.path);
    let Some(config) = configured(shared.home.as_deref()) else {
        return refuse("config.json cannot be read");
    };
    let trusted = shared
        .home
        .as_deref()
        .map(trusted_scripts)
        .unwrap_or_default();
    let now = shared.clock_ms();
    let mut guard = lock(&shared.inner);
    let inner = &mut *guard;
    shared.give_up_lost_claims(inner, now);
    let state = &mut inner.schedules;
    let Some(reg) = state.remote.get_mut(&key) else {
        return Err((
            ErrorCode::NotFound,
            "no schedule of this script is registered".into(),
        ));
    };
    if let Some(claim) = &reg.claim {
        return refuse(if claim.due_ms == params.due_ms {
            "another app claimed it"
        } else {
            "the last run is still running"
        });
    }
    if reg.pending_ms != Some(params.due_ms) {
        return refuse("the due time is not pending");
    }
    let enabled = config.script_enabled(&reg.trust_root(), &reg.path);
    let skip = if now > params.due_ms + GRACE_MS {
        Some(MISSED.to_owned())
    } else if !enabled {
        Some("switched off".to_owned())
    } else {
        reg.refused(&config, now, reg.untrusted(&trusted))
    };
    if let Some(reason) = skip {
        reg.pending_ms = None;
        reg.skipped(&mut state.alerts, now, &reason);
        shared.persist(inner);
        return refuse(&reason);
    }
    let before = reg.clone();
    let id = shared.secret_id("claim");
    reg.pending_ms = None;
    reg.claim = Some(Claim {
        id: id.clone(),
        due_ms: params.due_ms,
        claimed_ms: now,
        terminal_id: None,
    });
    let sha256 = reg.sha256.clone();
    // On disk before the app hears that it won: a due time is started once.
    if !shared.persist(inner) {
        inner.schedules.remote.insert(key, before);
        return Err(not_written());
    }
    Ok(json!(ScheduleClaimed {
        claimed: true,
        claim: Some(id),
        sha256: Some(sha256),
        reason: None,
    }))
}

/// The registration that holds the claim `id`.
fn claimed<'a>(
    remote: &'a mut Remote,
    id: &str,
) -> Result<&'a mut ScriptRegistration, (ErrorCode, String)> {
    remote
        .values_mut()
        .find(|r| r.claim.as_ref().is_some_and(|c| c.id == id))
        .ok_or_else(|| (ErrorCode::NotFound, "no such claim".into()))
}

/// `schedule.started`: the claimed run started in a terminal of the machine.
pub(super) fn started(shared: &Shared, params: ScheduleStarted) -> ApiResult {
    let now = shared.clock_ms();
    let mut guard = lock(&shared.inner);
    let inner = &mut *guard;
    shared.give_up_lost_claims(inner, now);
    let state = &mut inner.schedules;
    let reg = claimed(&mut state.remote, &params.claim)?;
    let Some(claim) = reg.claim.as_mut() else {
        unreachable!("claimed() finds a claim");
    };
    match &claim.terminal_id {
        Some(id) if *id == params.terminal_id => return Ok(json!({})),
        Some(_) => {
            return Err((
                ErrorCode::InvalidParams,
                "the run already started in another terminal".into(),
            ));
        }
        None => claim.terminal_id = Some(params.terminal_id.clone()),
    }
    let due_ms = claim.due_ms;
    reg.runs.push(ScheduleRun {
        terminal_id: params.terminal_id,
        due_ms,
        started_ms: now,
        ended_ms: None,
        exit_code: None,
        outcome: ScheduleOutcome::Running,
    });
    let over = reg.runs.len().saturating_sub(KEEP_RUNS);
    reg.runs.drain(..over);
    reg.record(&mut state.alerts, ScheduleOutcome::Running, now, None);
    shared.persist(inner);
    Ok(json!({}))
}

/// `schedule.ended`: the claimed run ended (its exit code) or did not start; ends the claim.
pub(super) fn ended(shared: &Shared, params: ScheduleEnded) -> ApiResult {
    let now = shared.clock_ms();
    let mut guard = lock(&shared.inner);
    let inner = &mut *guard;
    shared.give_up_lost_claims(inner, now);
    let state = &mut inner.schedules;
    let reg = claimed(&mut state.remote, &params.claim)?;
    let claim = reg.claim.take();
    let terminal = claim.and_then(|c| c.terminal_id);
    let (outcome, reason) = match (terminal.is_some(), params.exit_code, params.reason) {
        (_, Some(code), _) => outcome_of(Some(code)),
        (_, None, Some(reason)) => (ScheduleOutcome::Failed, Some(reason)),
        (true, None, None) => outcome_of(None),
        (false, None, None) => (
            ScheduleOutcome::Failed,
            Some("the run did not start".to_owned()),
        ),
    };
    if let Some(run) = (reg.runs.iter_mut()).find(|r| {
        Some(&r.terminal_id) == terminal.as_ref() && r.outcome == ScheduleOutcome::Running
    }) {
        run.outcome = outcome;
        run.exit_code = params.exit_code;
        run.ended_ms = Some(now);
    }
    reg.record(&mut state.alerts, outcome, now, reason);
    shared.persist(inner);
    Ok(json!({}))
}
