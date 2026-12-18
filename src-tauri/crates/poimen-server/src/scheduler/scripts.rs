//! Schedules of agent scripts (#1096, ADR 0020 "Scheduler"): the app registers the schedule of a
//! trusted project script (repository root, relative path, trusted hash) after the schedule
//! consent, and the server keeps the registration in `server.json`. A registration whose hash is
//! not stored with the consent in `trustedScripts` (#1357) waits. `schedule.list` reads the
//! script once per listing for its `triggers` and says why it cannot run. The firing (#1597) is
//! `script_runs.rs`: it reads the file again at each due time.

use std::collections::BTreeMap;
use std::path::{Component, Path};

use agent_scripts::{dir, expand, format, harness};
use poimen_core::gh_aw_events::{self, EventTrigger};
use poimen_core::gh_aw_schedule;
use poimen_core::github::repo_of;
use poimen_core::github_triggers::{self, GithubTrigger};
use poimen_core::schedules::{Schedules, Timing, script_path};
use poimen_core::script_trust::TrustedScripts;
use poimen_core::trust::sha256_hex;
use poimen_protocol::{
    ErrorCode, ScheduleInfo, ScheduleKind, ScheduleRegister, ScheduleResult, ScheduleRun,
    ScheduleUnregister, ScheduleUnregistered,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{ApiResult, Shared, lock};

/// The built-in variables nobody gives to a scheduled run.
const UNATTENDED: [&str; 2] = ["file", "selection"];

/// What `server.json` keeps of a registered script schedule.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ScriptRegistration {
    /// The repository root, absolute.
    pub(crate) root: String,
    /// Relative to `root`, `/` separated.
    pub(crate) path: String,
    /// The hash the user trusted with the schedule consent.
    pub(crate) sha256: String,
    /// Every due time up to here is handled: a registration counts from the time it was made
    /// (or its hash replaced) and has nothing to catch up.
    pub(crate) handled_ms: u64,
    /// Switched off in `triggers.disabledScripts`: nothing is caught up when it is switched on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) off: bool,
    /// The triggers of the last read that matched the registration (#1597): they tell the due
    /// times while the file is gone, changed or invalid, so such a due time is recorded as
    /// skipped.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) triggers: Vec<StoredTrigger>,
    /// The GitHub triggers of a bot as of that read, each with its position (#1843).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) github: Vec<super::github::StoredGithub>,
    /// The position of the event triggers of a gh-aw workflow that is switched on (#2193).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) events: Option<super::events::StoredEvents>,
    /// The last event that fired a trigger, in words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) last_trigger: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) last: Option<ScheduleResult>,
    /// The triggered runs, newest last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) runs: Vec<ScheduleRun>,
    /// A script of a remote machine (#1359): an app starts its runs (`remote.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) machine: Option<String>,
    /// A machine's script: the due time no app has claimed yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) pending_ms: Option<u64>,
    /// A machine's script: the due time an app claimed, until it reports the end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) claim: Option<super::remote::Claim>,
}

/// A trigger of a script as `server.json` keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StoredTrigger {
    pub(crate) cron: String,
    pub(crate) timezone: String,
}

impl ScriptRegistration {
    /// The key of its runs, starts and alerts: `script|<root>|<path>`, for a machine's script
    /// `script|<machine>::<root>|<path>`.
    pub(crate) fn key(&self) -> String {
        match &self.machine {
            Some(machine) => format!("script|{machine}::{}|{}", self.root, self.path),
            None => format!("script|{}|{}", self.root, self.path),
        }
    }
}

/// The registrations by root and path.
pub(crate) type Registrations = BTreeMap<(String, String), ScriptRegistration>;

/// The checked `root` and `path` of a request.
fn checked(root: &str, path: &str) -> Result<(String, String), String> {
    if !Path::new(root).is_absolute() {
        return Err("root must be an absolute directory".into());
    }
    Ok((root.to_owned(), checked_path(path)?))
}

/// The checked script path of a request, relative to its root and `/` separated.
pub(super) fn checked_path(path: &str) -> Result<String, String> {
    let path = script_path(path);
    let inside = format::path_stays_inside(&path)
        && !Path::new(&path)
            .components()
            .any(|c| matches!(c, Component::ParentDir));
    if path.is_empty() || !inside {
        return Err("path must be a file below root, relative to it".into());
    }
    Ok(path)
}

pub(super) fn checked_hash(sha256: &str) -> Result<String, String> {
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("sha256 must be 64 hexadecimal digits".into());
    }
    Ok(sha256.to_ascii_lowercase())
}

/// `schedule.register`: keeps (or replaces the hash of) the registration of a script.
pub(super) fn register(shared: &Shared, params: ScheduleRegister) -> ApiResult {
    let invalid = |e: String| (ErrorCode::InvalidParams, e);
    if params.machine.is_some() {
        return super::remote::register(shared, params);
    }
    if !params.triggers.is_empty() {
        return Err(invalid(
            "triggers are given only with machine; a local script is read".into(),
        ));
    }
    let (root, path) = checked(&params.root, &params.path).map_err(invalid)?;
    let sha256 = checked_hash(&params.sha256).map_err(invalid)?;
    let now = shared.clock_ms();
    let mut inner = lock(&shared.inner);
    let key = (root.clone(), path.clone());
    let before = inner.schedules.scripts.get(&key).cloned();
    if before.as_ref().is_some_and(|r| r.sha256 == sha256) {
        return Ok(json!({}));
    }
    // A new hash counts from now; its runs, last result and switch stay (a running run still
    // keeps the next one from overlapping).
    let kept = before.clone().unwrap_or_default();
    inner.schedules.scripts.insert(
        key.clone(),
        ScriptRegistration {
            root,
            path,
            sha256,
            handled_ms: now,
            triggers: Vec::new(),
            // Nothing from before the new consent starts a run.
            github: Vec::new(),
            events: None,
            ..kept
        },
    );
    if !shared.persist(&inner) {
        match before {
            Some(old) => inner.schedules.scripts.insert(key, old),
            None => inner.schedules.scripts.remove(&key),
        };
        return Err((
            ErrorCode::Internal,
            "server.json could not be written".into(),
        ));
    }
    Ok(json!({}))
}

/// `schedule.unregister`: forgets the registration of a script.
pub(super) fn unregister(shared: &Shared, params: ScheduleUnregister) -> ApiResult {
    if params.machine.is_some() {
        return super::remote::unregister(shared, params);
    }
    let (root, path) =
        checked(&params.root, &params.path).map_err(|e| (ErrorCode::InvalidParams, e))?;
    let mut inner = lock(&shared.inner);
    let key = (root, path);
    let Some(old) = inner.schedules.scripts.remove(&key) else {
        return Ok(json!(ScheduleUnregistered { removed: false }));
    };
    if !shared.persist(&inner) {
        inner.schedules.scripts.insert(key, old);
        return Err((
            ErrorCode::Internal,
            "server.json could not be written".into(),
        ));
    }
    Ok(json!(ScheduleUnregistered { removed: true }))
}

/// One trigger of a script: its cron expression and time zone as written, and the timing or why
/// it has none.
pub(super) struct Trigger {
    pub(super) cron: String,
    pub(super) timezone: String,
    pub(super) timing: Result<Timing, String>,
}

/// The trigger `i` of the frontmatter: `{schedule: "<cron>", timezone: "<tz>"}` (ADR 0020).
pub(super) fn trigger(i: usize, value: &Value) -> Trigger {
    let text = |key: &str| {
        value
            .get(key)
            .and_then(|v| v.as_str())
            .map(|v| v.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|v| !v.is_empty())
    };
    let (cron, timezone) = (text("schedule"), text("timezone"));
    let timing = match (&cron, &timezone) {
        // A gh-aw schedule that is none of the known forms (#1890).
        _ if value.get("error").is_some() => Err(text("error").unwrap_or_default()),
        (Some(cron), Some(timezone)) => Timing::parse(cron, timezone),
        (None, _) => Err("schedule must be a non-empty string".into()),
        (_, None) => Err("timezone must be a non-empty string".into()),
    }
    .map_err(|e| format!("triggers[{i}]: {e}"));
    Trigger {
        cron: cron.unwrap_or_default(),
        timezone: timezone.unwrap_or_default(),
        timing,
    }
}

/// Why the script itself cannot be scheduled, whatever its triggers say.
pub(super) fn script_reason(script: &format::Script) -> Option<String> {
    if let Some((name, _)) = script
        .inputs
        .iter()
        .find(|(_, input)| input.required && input.default.is_none())
    {
        return Some(format!(
            "the input {name} is required and has no default; nobody gives it to a scheduled run"
        ));
    }
    let output = script.output.path.as_deref().unwrap_or_default();
    if let Some(used) = expand::placeholders(&script.prompt)
        .into_iter()
        .chain(expand::placeholders(output))
        .find(|p| UNATTENDED.contains(p))
    {
        return Some(format!(
            "the script uses {{{used}}}; a scheduled run has no {used}"
        ));
    }
    let config = dir::user_config_dir().map(|d| d.join("config.json"));
    match harness::find(&script.harness, &[], config.as_deref()) {
        Err(e) => Some(format!("the harness cannot be used: {e}")),
        Ok(h) if h.triggered.is_none() => Some(format!(
            "the runner refuses a triggered run with the harness {}",
            h.id
        )),
        Ok(_) => None,
    }
}

/// Why a schedule or a bot's trigger does not run a script: it has no issue or pull request.
pub(super) fn event_reason(script: &format::Script) -> Option<String> {
    expand::placeholders(&script.prompt)
        .iter()
        .any(|p| expand::EVENT_EXPRESSIONS.contains(p))
        .then(|| poimen_core::gh_aw::NEEDS_EVENT.to_owned())
}

/// A trigger of a script: a schedule, a GitHub trigger of a bot (#1842) or an event of a gh-aw
/// workflow (#2193), or why it is none.
pub(super) enum AnyTrigger {
    Cron(Box<Trigger>),
    Github(Result<GithubTrigger, String>),
    Event(Result<EventTrigger, String>),
}

/// The triggers of `script` in their order.
pub(super) fn triggers(script: &format::Script) -> Vec<AnyTrigger> {
    script
        .triggers
        .iter()
        .enumerate()
        .map(|(i, value)| {
            // The YAML value of `agent-scripts`, read as JSON.
            let value = serde_json::to_value(value).unwrap_or(Value::Null);
            let event = (script.kind == format::Kind::GhAw)
                .then(|| gh_aw_events::parse(i, &value))
                .flatten();
            if let Some(event) = event {
                return AnyTrigger::Event(event);
            }
            match github_triggers::parse(i, &value) {
                Some(github) => AnyTrigger::Github(github),
                None => AnyTrigger::Cron(Box::new(trigger(i, &value))),
            }
        })
        .collect()
}

/// The entry of a GitHub trigger: `base` is an entry without a cron expression, `blocked` why the
/// script cannot run.
fn github_info(
    reg: &ScriptRegistration,
    blocked: Option<&String>,
    trigger: Result<GithubTrigger, String>,
    base: ScheduleInfo,
) -> ScheduleInfo {
    let trigger = match trigger {
        Ok(trigger) => trigger,
        Err(e) => {
            return ScheduleInfo {
                reason: Some(e),
                ..base
            };
        }
    };
    let reason = if github_triggers::is_bot_home(Path::new(&reg.root)) {
        blocked.cloned().or_else(|| reg.github_error(&trigger))
    } else {
        Some(github_triggers::BOTS_ONLY.to_owned())
    };
    let text = trigger.text();
    ScheduleInfo {
        key: format!("{}|github|{text}", base.key),
        github: Some(text),
        reason,
        ..base
    }
}

/// The entry of an event trigger of a gh-aw workflow; as `github_info`.
fn event_info(
    reg: &ScriptRegistration,
    blocked: Option<&String>,
    trigger: Result<EventTrigger, String>,
    base: ScheduleInfo,
) -> ScheduleInfo {
    let trigger = match trigger {
        Ok(trigger) => trigger,
        Err(e) => {
            return ScheduleInfo {
                key: format!("{}|github|{e}", base.key),
                github: Some("an event of GitHub".to_owned()),
                reason: Some(e),
                ..base
            };
        }
    };
    let reason = blocked.cloned().or_else(|| match &reg.events {
        Some(events) => events.error(),
        None => repo_of(Path::new(&reg.root))
            .is_none()
            .then(|| "the repository has no GitHub remote".to_owned()),
    });
    let text = trigger.text();
    ScheduleInfo {
        key: format!("{}|github|{text}", base.key),
        github: Some(text),
        reason,
        ..base
    }
}

/// What the listing shows of the registration `reg`: one schedule per trigger, or one without a
/// cron expression when the script or its triggers cannot be read.
pub(super) fn infos(
    reg: &ScriptRegistration,
    config: &Schedules,
    trusted: &TrustedScripts,
    now: u64,
) -> Vec<ScheduleInfo> {
    let enabled = config.script_enabled(&reg.root, &reg.path);
    let info = |cron: &str, timezone: &str, reason: Option<String>, next_ms: Option<u64>| {
        let key = if cron.is_empty() {
            reg.key()
        } else {
            format!("{}|{cron}|{timezone}", reg.key())
        };
        ScheduleInfo {
            key,
            kind: ScheduleKind::Script,
            cron: cron.to_owned(),
            timezone: timezone.to_owned(),
            dir: reg.root.clone(),
            mode: reg.path.clone(),
            root: Some(reg.root.clone()),
            path: Some(reg.path.clone()),
            enabled,
            reason,
            next_ms,
            last: reg.last.clone(),
            ..ScheduleInfo::default()
        }
    };
    let mut out = infos_of(reg, config, trusted, now, enabled, info);
    // The runs belong to the script, not to one trigger: listed once, so the Runs view shows each
    // run once.
    if let Some(first) = out.first_mut() {
        first.runs = reg.runs.clone();
        first.triggered_by = reg.last_trigger.clone();
    }
    out
}

fn infos_of(
    reg: &ScriptRegistration,
    config: &Schedules,
    trusted: &TrustedScripts,
    now: u64,
    enabled: bool,
    info: impl Fn(&str, &str, Option<String>, Option<u64>) -> ScheduleInfo,
) -> Vec<ScheduleInfo> {
    let script = match read(reg, trusted) {
        Ok(script) => script,
        Err(reason) => return vec![info("", "", Some(reason), None)],
    };
    if script.triggers.is_empty() {
        let reason = "the script has no triggers".to_owned();
        return vec![info("", "", Some(reason), None)];
    }
    let blocked = script_reason(&script);
    let after = reg.handled_ms.max(now);
    let needs_event = event_reason(&script);
    triggers(&script)
        .into_iter()
        .map(|t| {
            let t = match t {
                AnyTrigger::Cron(t) => t,
                AnyTrigger::Github(t) => {
                    let blocked = blocked.as_ref().or(needs_event.as_ref());
                    return github_info(reg, blocked, t, info("", "", None, None));
                }
                AnyTrigger::Event(t) => {
                    return event_info(reg, blocked.as_ref(), t, info("", "", None, None));
                }
            };
            let reason = (blocked.clone())
                .or_else(|| needs_event.clone())
                .or_else(|| t.timing.as_ref().err().cloned());
            let next_ms = match &t.timing {
                Ok(timing) if enabled && !config.paused && reason.is_none() => {
                    timing.next_after(after)
                }
                _ => None,
            };
            info(&t.cron, &t.timezone, reason, next_ms)
        })
        .collect()
}

/// The script of a registration, read once; `Err` says why it cannot be scheduled.
pub(super) fn read(
    reg: &ScriptRegistration,
    trusted: &TrustedScripts,
) -> Result<format::Script, String> {
    let root = Path::new(&reg.root);
    let user = dir::user_scripts_dir().is_some_and(|d| d == root);
    if user || !root.join(".git").exists() {
        return Err(
            "a user script has no repository; its schedule is not run in this version".into(),
        );
    }
    let file = root.join(&reg.path);
    let bytes = std::fs::read(&file).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "the script was removed".to_owned(),
        _ => format!("the script cannot be read: {e}"),
    })?;
    if sha256_hex(&bytes) != reg.sha256 {
        return Err("the script changed since it was registered; it waits for trust".into());
    }
    let stored = trusted
        .get(&reg.root)
        .and_then(|files| files.get(&reg.path));
    match stored {
        Some(s) if s.sha256 == reg.sha256 && s.schedule => {}
        Some(s) if s.sha256 == reg.sha256 => {
            return Err(
                "the script is trusted for manual runs only; its schedule waits for consent".into(),
            );
        }
        _ => {
            return Err("the script is not trusted with this content; it waits for trust".into());
        }
    }
    match dir::load_bytes(&file, bytes) {
        Err(e) => Err(format!("the script cannot be read: {e}")),
        Ok(Err(invalid)) => {
            let errors = invalid
                .errors
                .iter()
                .map(|e| format!("{}: {}", e.key, e.reason))
                .collect::<Vec<_>>()
                .join("; ");
            Err(format!("the script is invalid: {errors}"))
        }
        Ok(Ok(mut script)) => {
            if script.kind == format::Kind::GhAw {
                let on = script.extra.get("on");
                script.triggers = gh_aw_schedule::of(on, &script.file);
                script.triggers.extend(gh_aw_events::of(on, &script.file));
            }
            Ok(script)
        }
    }
}
