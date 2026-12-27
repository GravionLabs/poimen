//! The requests of the scheduler: `schedule.*` and `pr_watch.*`.

use poimen_protocol::{
    ErrorCode, Request, ScheduleAckAlerts, ScheduleAlerts, ScheduleInfo, ScheduleList,
};
use serde_json::json;

use super::{ScriptRegistration, configured, pr_watch, remote, scripts};
use crate::{ApiResult, Shared, lock, parsed};

/// Whether `method` is one of this module's.
pub(crate) fn handles(method: &str) -> bool {
    method.starts_with("schedule.") || method.starts_with("pr_watch.")
}

/// `schedule.list`: the schedules of the user config with what the server keeps of them, then
/// the registered script schedules (#1096).
fn list(shared: &Shared) -> ApiResult {
    let config = configured(shared.home.as_deref()).unwrap_or_default();
    let trusted = shared
        .home
        .as_deref()
        .map(poimen_core::script_trust::trusted_scripts)
        .unwrap_or_default();
    let now = shared.clock_ms();
    let registrations: Vec<ScriptRegistration> = lock(&shared.inner)
        .schedules
        .scripts
        .values()
        .cloned()
        .collect();
    // Read outside the lock: each lists by reading its file.
    let scripts = registrations
        .iter()
        .flat_map(|r| scripts::infos(r, &config, &trusted, now));
    let inner = lock(&shared.inner);
    let remote = remote::infos(&inner.schedules.remote, &config, &trusted, now);
    let schedules = config
        .list
        .iter()
        .map(|s| {
            let entry = inner.schedules.entries.get(&s.key);
            let after = entry.map_or(now, |e| e.handled_ms.max(now));
            ScheduleInfo {
                key: s.key.clone(),
                cron: s.cron.clone(),
                timezone: s.timezone.clone(),
                dir: s.dir.clone(),
                mode: s.mode.clone(),
                enabled: s.enabled,
                next_ms: (s.enabled && !config.paused)
                    .then(|| s.timing.next_after(after))
                    .flatten(),
                last: entry.and_then(|e| e.last.clone()),
                runs: entry.map(|e| e.runs.clone()).unwrap_or_default(),
                ..ScheduleInfo::default()
            }
        })
        .chain(scripts)
        .chain(remote)
        .collect();
    Ok(json!(ScheduleList {
        paused: config.paused,
        schedules,
    }))
}

/// The methods of [`handles`].
pub(crate) fn dispatch(shared: &Shared, request: &Request) -> ApiResult {
    match request.method.as_str() {
        "schedule.list" => list(shared),
        "schedule.alerts" => alerts(shared),
        "schedule.ack_alerts" => ack_alerts(shared, parsed(request)?),
        "schedule.register" => scripts::register(shared, parsed(request)?),
        "schedule.unregister" => scripts::unregister(shared, parsed(request)?),
        "schedule.claim" => remote::claim(shared, parsed(request)?),
        "schedule.started" => remote::started(shared, parsed(request)?),
        "schedule.ended" => remote::ended(shared, parsed(request)?),
        "pr_watch.set" => pr_watch::set(shared, parsed(request)?),
        "pr_watch.list" => pr_watch::list(shared),
        "pr_watch.ack" => pr_watch::ack(shared, parsed(request)?),
        other => Err((ErrorCode::UnknownMethod, format!("unknown method {other}"))),
    }
}

/// `schedule.alerts`: what no app has acknowledged yet.
fn alerts(shared: &Shared) -> ApiResult {
    let inner = lock(&shared.inner);
    Ok(json!(ScheduleAlerts {
        alerts: inner.schedules.alerts.list().to_vec(),
    }))
}

/// `schedule.ack_alerts`: removes the alerts an app has shown.
fn ack_alerts(shared: &Shared, params: ScheduleAckAlerts) -> ApiResult {
    let mut inner = lock(&shared.inner);
    if inner.schedules.alerts.ack(params.up_to) {
        shared.persist(&inner);
    }
    Ok(json!({}))
}
