//! The schedule consent of a project agent script (#1357, ADR 0020 "Limits and consent"): what the
//! trust dialog shows of a script with `triggers` (its schedule, the tools a triggered run keeps and
//! drops), and the registrations with the local `poimen-server` (`schedule.register` and
//! `schedule.unregister`, #1096). The consent lives in `trustedScripts` of the user config; the
//! server keeps registrations and the app keeps them in line with the consent: a consented,
//! unchanged script is registered, every other registration is removed. Remote spaces register
//! nothing here: a machine's scripts are registered with `machine` by `crate::schedules::remote`
//! (#1599), and this reconcile leaves those registrations alone.

use std::collections::BTreeSet;
use std::path::Path;

use agent_scripts::{dir, format, harness};
use poimen_client::protocol::{ScheduleKind, ScheduleList};
use poimen_core::gh_aw_events;
use poimen_core::gh_aw_schedule;
use poimen_core::github_triggers;
use poimen_core::schedules::{Timing, script_path};
use poimen_core::script_trust::{
    ScriptTrust, TrustedScripts, schedule_consent, script_trust, trust_script, trusted_scripts,
};
use poimen_core::trust::sha256_hex;
use serde::Serialize;
use serde_json::{Value, json};

use super::edit::{Place, Places, target, with_places};
use super::run::Ask;

/// One trigger as the dialog shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggerAsk {
    pub cron: String,
    pub timezone: String,
    /// A GitHub trigger (#1842) or an event trigger of a gh-aw workflow (#2193) in words; `cron`
    /// and `timezone` are then empty.
    pub github: Option<String>,
    /// The next due time (milliseconds); `None` when the trigger cannot be read or never matches.
    pub next_ms: Option<u64>,
    /// Why the trigger cannot be read, or why a GitHub trigger never starts a run.
    pub error: Option<String>,
}

/// What the trust dialog says about the schedule of a script with `triggers`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleAsk {
    pub triggers: Vec<TriggerAsk>,
    /// The tool entries of the script that a triggered run keeps (ADR 0020 "Tools of a triggered
    /// run"); the runner may narrow their rules further.
    pub tools: Vec<String>,
    /// The tool entries a triggered run drops.
    pub dropped: Vec<String>,
    /// Why the runner refuses a triggered run of the script's harness.
    pub refused: Option<String>,
    /// A gh-aw workflow with `safe-outputs`: a triggered run collects them for review.
    pub safe_outputs: bool,
}

/// The `on.schedule` (#1890) and the event triggers (#2193) of a gh-aw workflow as the triggers
/// of its script.
pub fn with_gh_aw_triggers(script: &mut format::Script) {
    if script.kind == format::Kind::GhAw {
        let on = script.extra.get("on");
        script.triggers = gh_aw_schedule::of(on, &script.file);
        script.triggers.extend(gh_aw_events::of(on, &script.file));
    }
}

/// The name of a tool entry: the part before its `(` (ADR 0019).
fn tool_name(entry: &str) -> &str {
    entry.split_once('(').map_or(entry, |(name, _)| name)
}

/// The trigger `value` of the frontmatter, `{schedule, timezone}`, with its next due time after
/// `now_ms`, or a GitHub trigger, which `no_github` says why it never starts a run.
fn trigger(i: usize, value: &Value, now_ms: u64, no_github: Option<&str>) -> TriggerAsk {
    // Only the script of a gh-aw workflow gets these entries from poimen; in an agent script the
    // server does not read them.
    if let Some(event) = gh_aw_events::parse(i, value) {
        let (github, error) = match event {
            Ok(t) => (Some(t.text()), None),
            Err(e) => (None, Some(e)),
        };
        return TriggerAsk {
            cron: String::new(),
            timezone: String::new(),
            github,
            next_ms: None,
            error,
        };
    }
    if let Some(github) = github_triggers::parse(i, value) {
        let (github, error) = match github {
            Ok(t) => (Some(t.text()), no_github.map(str::to_owned)),
            Err(e) => (None, Some(e)),
        };
        return TriggerAsk {
            cron: String::new(),
            timezone: String::new(),
            github,
            next_ms: None,
            error,
        };
    }
    let text = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .map(|v| v.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|v| !v.is_empty())
    };
    let (cron, timezone) = (text("schedule"), text("timezone"));
    let timing = match (&cron, &timezone) {
        (Some(cron), Some(timezone)) => Timing::parse(cron, timezone),
        (None, _) => Err("schedule must be a non-empty string".into()),
        (_, None) => Err("timezone must be a non-empty string".into()),
    };
    let timing = match text("error") {
        Some(error) => Err(error),
        None => timing,
    };
    let (next_ms, error) = match timing {
        Ok(timing) => (timing.next_after(now_ms), None),
        Err(e) => (None, Some(e)),
    };
    TriggerAsk {
        cron: cron.unwrap_or_default(),
        timezone: timezone.unwrap_or_default(),
        github: None,
        next_ms,
        error,
    }
}

/// The schedule of `script` for the dialog, with the harness definition `found` (as the runner
/// finds it); `None` for a script without `triggers`. `no_github`: why its GitHub triggers never
/// start a run (no bot, or on a machine).
pub fn schedule_ask(
    script: &format::Script,
    found: Result<harness::Harness, String>,
    now_ms: u64,
    no_github: Option<&str>,
) -> Option<ScheduleAsk> {
    if script.triggers.is_empty() {
        return None;
    }
    let triggers = script
        .triggers
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let value = serde_json::to_value(t).unwrap_or(Value::Null);
            trigger(i, &value, now_ms, no_github)
        })
        .collect();
    let (limits, refused) = match found {
        Ok(h) => match h.triggered {
            Some(limits) => (Some(limits), None),
            None => (
                None,
                Some(format!(
                    "the runner refuses a triggered run with the harness {}",
                    h.id
                )),
            ),
        },
        Err(e) => (None, Some(format!("the harness cannot be used: {e}"))),
    };
    let kept = |entry: &str| {
        limits.as_ref().is_some_and(|l| {
            let name = tool_name(entry);
            l.read_tools.iter().chain(&l.write_tools).any(|t| t == name)
        })
    };
    let (tools, dropped) = script.tools.iter().cloned().partition(|t| kept(t));
    let safe_outputs =
        script.kind == format::Kind::GhAw && script.extra.get("safe-outputs").is_some();
    Some(ScheduleAsk {
        triggers,
        tools,
        dropped,
        refused,
        safe_outputs,
    })
}

/// [`schedule_ask`] with the harness definition of the runner's user config and the current time.
pub fn schedule_of(script: &format::Script) -> Option<ScheduleAsk> {
    let config = dir::user_config_dir().map(|d| d.join("config.json"));
    let found = harness::find(&script.harness, &[], config.as_deref());
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    // `<root>/.agents/scripts/<file>`.
    let root = script.file.ancestors().nth(3);
    let bot = root.is_some_and(github_triggers::is_bot_home);
    let no_github = (!bot).then_some(github_triggers::BOTS_ONLY);
    schedule_ask(script, found, now, no_github)
}

/// The registered scripts of `list` as repository root and relative path: those of this machine
/// (`machine` `None`), or those of a machine (#1599). A script with two triggers is listed once.
pub fn registered_scripts(list: ScheduleList, machine: Option<&str>) -> Vec<(String, String)> {
    let scripts: BTreeSet<(String, String)> = (list.schedules.into_iter())
        .filter(|s| s.kind == ScheduleKind::Script && s.machine.as_deref() == machine)
        .filter_map(|s| Some((s.root?, s.path?)))
        .collect();
    scripts.into_iter().collect()
}

/// The registrations of a server.
pub trait ScheduleServer {
    /// The registered scripts, as repository root and relative path.
    fn registered(&self) -> Result<Vec<(String, String)>, String>;
    fn register(&self, root: &str, path: &str, sha256: &str) -> Result<(), String>;
    fn unregister(&self, root: &str, path: &str) -> Result<(), String>;
}

impl ScheduleServer for poimen_client::Client {
    fn registered(&self) -> Result<Vec<(String, String)>, String> {
        let result = self
            .request("schedule.list", json!({}))
            .map_err(|e| e.to_string())?;
        let list: ScheduleList =
            serde_json::from_value(result).map_err(|e| format!("schedule.list: {e}"))?;
        Ok(registered_scripts(list, None))
    }

    fn register(&self, root: &str, path: &str, sha256: &str) -> Result<(), String> {
        let params = json!({ "root": root, "path": path, "sha256": sha256 });
        self.request("schedule.register", params)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn unregister(&self, root: &str, path: &str) -> Result<(), String> {
        self.request("schedule.unregister", json!({ "root": root, "path": path }))
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

/// The hash of the script `path` in `root` when its current content is trusted with the schedule
/// consent; `None` for a file that is gone, changed or trusted without the consent.
fn consented(store: &TrustedScripts, root: &str, path: &str) -> Option<String> {
    let bytes = std::fs::read(Path::new(root).join(path)).ok()?;
    schedule_consent(store, root, path, &bytes).then(|| sha256_hex(&bytes))
}

/// Registers the script `path` in `root` when it is consented and unchanged, else removes its
/// registration: after a trust, a save, a delete or a new file.
pub fn sync(
    server: &impl ScheduleServer,
    store: &TrustedScripts,
    root: &str,
    path: &str,
) -> Result<(), String> {
    match consented(store, root, path) {
        Some(hash) => server.register(root, path, &hash),
        None => server.unregister(root, path),
    }
}

/// At the start of the app (and when the scripts of a space change): every consented, unchanged
/// script of the repository `roots` is registered, every registration without a consent (in any
/// root) is removed. All of it is tried; the errors are joined.
pub fn reconcile(
    server: &impl ScheduleServer,
    store: &TrustedScripts,
    roots: &[String],
) -> Result<(), String> {
    let mut errors = Vec::new();
    let mut note = |what: &str, root: &str, path: &str, result: Result<(), String>| {
        if let Err(e) = result {
            errors.push(format!("{what} {root}/{path}: {e}"));
        }
    };
    for root in roots {
        let consents = store.get(root).into_iter().flatten();
        for (path, _) in consents.filter(|(_, entry)| entry.schedule) {
            if let Some(hash) = consented(store, root, path) {
                note("register", root, path, server.register(root, path, &hash));
            }
        }
    }
    match server.registered() {
        Ok(registered) => {
            for (root, path) in registered {
                let path = script_path(&path);
                if consented(store, &root, &path).is_none() {
                    note("unregister", &root, &path, server.unregister(&root, &path));
                }
            }
        }
        Err(e) => errors.push(format!("schedule.list: {e}")),
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

/// The repository roots of the space directories `dirs` (on this machine), without repeats.
fn roots_of(dirs: &[String]) -> Vec<String> {
    let roots: BTreeSet<String> = dirs
        .iter()
        .filter(|d| !d.is_empty())
        .map(|d| super::text(&dir::project_root(Path::new(d))))
        .collect();
    roots.into_iter().collect()
}

/// Brings the registrations of the local server in line with the consents, for the space
/// directories `dirs` of this machine; the app calls it at its start. A remote space is never
/// passed: a machine's scripts are registered with `machine` by `crate::schedules::remote` (#1599).
#[tauri::command]
pub async fn scripts_schedules_reconcile(dirs: Vec<String>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let home =
            crate::home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
        let store = trusted_scripts(&home);
        reconcile(&poimen_client::Client::default(), &store, &roots_of(&dirs))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// [`sync`] of the script `root`/`path` with the local server and the store under `home`.
pub fn sync_local(home: &Path, root: &str, path: &str) -> Result<(), String> {
    let store = trusted_scripts(home);
    sync(&poimen_client::Client::default(), &store, root, path)
}

/// The answer of `scripts_trust`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum TrustOutcome {
    /// Stored; `schedule_error` says why the registration could not follow.
    #[serde(rename_all = "camelCase")]
    Trusted {
        #[serde(skip_serializing_if = "Option::is_none")]
        schedule_error: Option<String>,
    },
    /// The file is not what the dialog showed: nothing was stored, here is the new read.
    Ask(Ask),
}

/// One read of a project script: what the dialog shows, the bytes read and the key in
/// `trustedScripts` (repository root, relative path).
type Read = (Ask, Vec<u8>, (String, String));

/// One read of the project script `file` with what the trust dialog shows of it.
fn read_ask(
    places: &Places,
    store: &TrustedScripts,
    place: Place,
    file: &str,
) -> Result<Read, String> {
    let found = target(places, place, file)?;
    let key = found.trust.ok_or("not a project script")?;
    let bytes = std::fs::read(&found.path).map_err(|e| format!("{}: {e}", found.path.display()))?;
    let mut script = match dir::load_bytes(&found.path, bytes.clone()).map_err(|e| e.to_string())? {
        Ok(script) => script,
        Err(_) => return Err(format!("{file} is not a valid script")),
    };
    with_gh_aw_triggers(&mut script);
    let state = script_trust(store, &key.0, &key.1, &bytes);
    let ask = Ask {
        name: script.name.clone(),
        path: super::text(&found.path),
        text: String::from_utf8_lossy(&bytes).into_owned(),
        hash: sha256_hex(&bytes),
        changed: state == ScriptTrust::Changed,
        trusted: state == ScriptTrust::Trusted,
        schedule: schedule_of(&script),
    };
    Ok((ask, bytes, key))
}

/// What the trust dialog shows of the project script `file`, opened from the Scripts tab ("Schedule
/// needs consent"). Read only.
pub fn ask_trust(
    places: &Places,
    store: &TrustedScripts,
    place: Place,
    file: &str,
) -> Result<Ask, String> {
    read_ask(places, store, place, file).map(|(ask, _, _)| ask)
}

/// Stores the trust the dialog of the Scripts tab answered: the content whose hash is `hash`, with
/// the schedule consent when `schedule` is set and the script has `triggers`. Another content asks
/// again and stores nothing. Returns the key in `trustedScripts` of what was stored.
pub fn answer_trust(
    places: &Places,
    home: &Path,
    place: Place,
    file: &str,
    hash: &str,
    schedule: bool,
) -> Result<Result<(String, String), Ask>, String> {
    let (ask, bytes, (root, path)) = read_ask(places, &trusted_scripts(home), place, file)?;
    if ask.hash != hash {
        return Ok(Err(ask));
    }
    let consent = schedule && ask.schedule.is_some();
    trust_script(home, &root, &path, &bytes, consent)?;
    Ok(Ok((root, path)))
}

/// The trust dialog of the project script `file` of the space directory `dir`, without a run.
#[tauri::command]
pub async fn scripts_trust_ask(
    dir: String,
    file: String,
    place: Option<Place>,
) -> Result<Ask, String> {
    with_places(Some(dir), move |places, home| {
        let place = place.unwrap_or(Place::Project);
        ask_trust(places, &trusted_scripts(home), place, &file)
    })
    .await
}

/// Answers the trust dialog opened from the Scripts tab: stores the trust (with the schedule
/// consent when `schedule` is set), then registers or removes the schedule with the local server.
#[tauri::command]
pub async fn scripts_trust(
    dir: String,
    file: String,
    hash: String,
    schedule: bool,
    place: Option<Place>,
) -> Result<TrustOutcome, String> {
    with_places(Some(dir), move |places, home| {
        let place = place.unwrap_or(Place::Project);
        Ok(
            match answer_trust(places, home, place, &file, &hash, schedule)? {
                Ok((root, path)) => TrustOutcome::Trusted {
                    schedule_error: sync_local(home, &root, &path).err(),
                },
                Err(ask) => TrustOutcome::Ask(ask),
            },
        )
    })
    .await
}

#[cfg(test)]
#[path = "scripts_schedule_tests.rs"]
mod tests;
