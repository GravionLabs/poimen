//! `scripts.list` and `scripts.read` (#1097, ADR 0019 "poimen as a host"): the project scripts of
//! the repositories of this server's spaces, read with the `agent-scripts` library (no parser of
//! our own), so the app can list and run the scripts of a space on this machine. Only a root of a
//! space's directory is read, and only files directly in its `.agents/scripts/` and the gh-aw
//! workflows of its `.github/workflows/` (ADR 0038). A listed root is watched: a change of a file
//! there publishes `scripts.changed`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use agent_scripts::dir::{self, GH_AW_WORKFLOWS, Loaded, PROJECT_SCRIPTS};
use agent_scripts::format::Kind;
use agent_scripts::{expand, format, gh_aw};
use poimen_core::gh_aw as host_gh_aw;
use poimen_core::gh_aw_events;
use poimen_core::gh_aw_schedule;
use poimen_core::github_triggers;
use poimen_core::script_runner;
use poimen_core::script_watch::{self, Handle};
use poimen_core::trust::sha256_hex;
use poimen_protocol::TerminalStatus;
use poimen_protocol::{
    self as proto, ErrorCode, Event, Request, SafeOutputAdd, SafeOutputResolve, SafeOutputRun,
    SafeOutputsList, ScriptInfo, ScriptInputInfo, ScriptListing, ScriptReadResult, ScriptsList,
    ScriptsRead,
};
use serde_json::json;

use crate::{ApiResult, Inner, Shared, lock, parsed, safe_outputs};

/// The running watches of `.agents/scripts/`, by repository root, and the safe outputs of the
/// local gh-aw runs (#1889).
#[derive(Default)]
pub(crate) struct State {
    watches: Mutex<HashMap<PathBuf, Handle>>,
    safe_outputs: Mutex<safe_outputs::Store>,
}

impl State {
    /// With the previews kept beside `state_file` (#2217).
    pub(crate) fn load(state_file: &Path) -> Self {
        let dir = state_file.with_file_name("safe-outputs");
        Self {
            watches: Mutex::default(),
            safe_outputs: Mutex::new(safe_outputs::Store::load(dir)),
        }
    }
}

/// Ends the restored runs without a running terminal; call once the terminals are adopted.
pub(crate) fn restored(shared: &Shared, inner: &Inner) {
    let mut store = lock(&shared.scripts.safe_outputs);
    store.restored(|id| {
        let running = |t: &crate::TerminalEntry| t.info.status != TerminalStatus::Exited;
        inner
            .terminals
            .iter()
            .any(|t| t.info.id == id && running(t))
    });
    log_warnings(shared, &mut store);
}

/// Logs what the store could not write.
fn log_warnings(shared: &Shared, store: &mut safe_outputs::Store) {
    for warning in store.take_warnings() {
        shared.log("safe outputs", &warning);
    }
}

/// The `scripts.*` methods.
pub(crate) fn dispatch(shared: &Arc<Shared>, request: &Request) -> ApiResult {
    match request.method.as_str() {
        "scripts.list" => list(shared, parsed(request)?),
        "scripts.read" => read(parsed(request)?, shared),
        "scripts.safe_outputs_start" => {
            let run: SafeOutputRun = parsed(request)?;
            let now = shared.clock_ms();
            let mut store = lock(&shared.scripts.safe_outputs);
            let started = store.start(run, now);
            log_warnings(shared, &mut store);
            started.map_err(|e| (ErrorCode::Conflict, e))?;
            Ok(json!({}))
        }
        "scripts.safe_output_add" => {
            let add: SafeOutputAdd = parsed(request)?;
            let now = shared.clock_ms();
            let item = {
                let mut store = lock(&shared.scripts.safe_outputs);
                store.add(&add, now).map_err(|e| match e {
                    safe_outputs::AddError::NoRun => {
                        (ErrorCode::NotFound, format!("unknown run {}", add.run))
                    }
                    safe_outputs::AddError::Refused(message) => invalid(message),
                })?
            };
            // Under the lock, as every publish.
            let _inner = lock(&shared.inner);
            shared.publish(Event::SafeOutputAdded {
                run: add.run,
                item: item.clone(),
            });
            Ok(json!(item))
        }
        "scripts.safe_outputs_list" => {
            let params: SafeOutputsList = parsed(request)?;
            end_lost_safe_outputs(shared);
            let now = shared.clock_ms();
            let mut store = lock(&shared.scripts.safe_outputs);
            let runs = store.list(params.run.as_deref(), now);
            log_warnings(shared, &mut store);
            Ok(json!(runs))
        }
        "scripts.safe_output_resolve" => {
            let params: SafeOutputResolve = parsed(request)?;
            end_lost_safe_outputs(shared);
            let now = shared.clock_ms();
            let mut store = lock(&shared.scripts.safe_outputs);
            let resolved = store.resolve(&params, now);
            log_warnings(shared, &mut store);
            resolved.map_err(|e| match e {
                safe_outputs::ResolveError::NotFound => (
                    ErrorCode::NotFound,
                    format!("the run {} has no item {}", params.run, params.item),
                ),
                safe_outputs::ResolveError::Refused(message) => (ErrorCode::Conflict, message),
            })?;
            Ok(json!({}))
        }
        other => Err((ErrorCode::UnknownMethod, format!("unknown method {other}"))),
    }
}

/// The terminal of a run exited or is closed: called where the server notes either.
pub(crate) fn terminal_ended(shared: &Shared, terminal_id: &str, now: u64) {
    let mut store = lock(&shared.scripts.safe_outputs);
    store.ended(terminal_id, now);
    log_warnings(shared, &mut store);
}

/// Ends the runs that registered when their terminal was gone already.
fn end_lost_safe_outputs(shared: &Shared) {
    let open = lock(&shared.scripts.safe_outputs).open_terminals();
    let lost: Vec<String> = {
        let inner = lock(&shared.inner);
        open.into_iter()
            .filter(|id| {
                !inner
                    .terminals
                    .iter()
                    .any(|t| t.info.id == *id && t.info.status != TerminalStatus::Exited)
            })
            .collect()
    };
    let now = shared.clock_ms();
    for id in lost {
        terminal_ended(shared, &id, now);
    }
}

fn invalid(message: String) -> (ErrorCode, String) {
    (ErrorCode::InvalidParams, message)
}

/// Whether two paths name the same directory, also through a link.
fn same(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

/// The repository roots of the spaces' directories and of their terminals' directories.
fn space_roots(shared: &Shared) -> Vec<PathBuf> {
    let dirs: Vec<String> = {
        let inner = lock(&shared.inner);
        let spaces = inner.layout.spaces.iter().map(|s| s.cwd.clone());
        let terminals = inner.terminals.iter().map(|t| t.info.cwd.clone());
        spaces.chain(terminals).collect()
    };
    let mut roots: Vec<PathBuf> = dirs
        .iter()
        .filter(|d| !d.trim().is_empty())
        .map(|d| dir::project_root(Path::new(d)))
        .collect();
    roots.sort();
    roots.dedup();
    roots
}

/// The repository root of `root` (a space directory or a root), when it is that of a space.
fn space_root(shared: &Shared, root: &str) -> Result<PathBuf, (ErrorCode, String)> {
    if root.trim().is_empty() {
        return Err(invalid("root must not be empty".into()));
    }
    let wanted = dir::project_root(Path::new(root));
    space_roots(shared)
        .into_iter()
        .find(|r| same(r, &wanted))
        .ok_or_else(|| {
            invalid(format!(
                "{root} is not the repository of a space of this server"
            ))
        })
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The file `path` (`.agents/scripts/<file>.md` or `.github/workflows/<file>.md`) of `root`;
/// anything else, and a file whose link leads out of that directory, is refused.
fn script_file(root: &Path, path: &str) -> Result<PathBuf, (ErrorCode, String)> {
    let refused = || {
        invalid(format!(
            "{path} is not a file of {PROJECT_SCRIPTS}/ or {GH_AW_WORKFLOWS}/"
        ))
    };
    let (directory, name) = [PROJECT_SCRIPTS, GH_AW_WORKFLOWS]
        .into_iter()
        .find_map(|d| {
            let name = path.strip_prefix(d)?.strip_prefix('/')?;
            Some((d, name))
        })
        .filter(|(_, n)| n.ends_with(".md") && !n.contains(['/', '\\', '\0']) && *n != ".md")
        .ok_or_else(refused)?;
    let scripts = root.join(directory);
    let file = scripts.join(name);
    let missing = |e: std::io::Error| invalid(format!("{path}: {e}"));
    let real_root = root.canonicalize().map_err(missing)?;
    let real_dir = scripts.canonicalize().map_err(missing)?;
    let real_file = file.canonicalize().map_err(missing)?;
    if !real_dir.starts_with(&real_root) || real_file.parent() != Some(real_dir.as_path()) {
        return Err(refused());
    }
    Ok(file)
}

/// The entry of a script as the library loaded it; `sha256` is the hash of the content it read.
fn info(loaded: Loaded, sha256: String) -> ScriptInfo {
    let name = match &loaded {
        Ok(s) => s.name.clone(),
        Err(i) => i.name.clone(),
    };
    let gh_aw = match &loaded {
        Ok(s) => s.kind == Kind::GhAw,
        Err(i) => gh_aw::is_workflow_path(&i.file),
    };
    let notices = match (&loaded, gh_aw) {
        // A run there gets no safe-output tools (#1889 collects those of local runs only).
        (Ok(s), true) => host_gh_aw::notices(
            s.warnings.iter().map(ToString::to_string),
            s.extra
                .get("safe-outputs")
                .and_then(|v| serde_json::to_value(v).ok())
                .as_ref(),
            host_gh_aw::Place::Remote,
        ),
        _ => Vec::new(),
    };
    let mut notices = notices;
    if let (Ok(s), true) = (&loaded, gh_aw)
        && !gh_aw_schedule::of::<_, serde_json::Value>(s.extra.get("on"), &s.file).is_empty()
    {
        notices.push(host_gh_aw::SCHEDULE_LOCAL_ONLY.to_owned());
    }
    if let (Ok(s), true) = (&loaded, gh_aw)
        && !gh_aw_events::of::<_, serde_json::Value>(s.extra.get("on"), &s.file).is_empty()
    {
        notices.push(host_gh_aw::EVENTS_LOCAL_ONLY.to_owned());
    }
    let needs_event = match &loaded {
        Ok(s) => expand::placeholders(&s.prompt)
            .iter()
            .any(|p| expand::EVENT_EXPRESSIONS.contains(p)),
        Err(_) => false,
    };
    let (mut inputs, mut uses_file, mut uses_selection) = (Vec::new(), false, false);
    let (file, description, harness, triggers, errors) = match loaded {
        Ok(s) => {
            // `{ schedule, timezone }` (ADR 0020); the library keeps the entries as written.
            let triggers = s
                .triggers
                .iter()
                .map(|t| {
                    let github = serde_json::to_value(t).ok();
                    if let Some(text) = github.as_ref().and_then(github_triggers::list_text) {
                        return text;
                    }
                    let field = |key: &str| t.get(key).and_then(|v| v.as_str());
                    match (field("schedule"), field("timezone")) {
                        (Some(cron), Some(zone)) => format!("schedule {cron} ({zone})"),
                        (Some(cron), None) => format!("schedule {cron}"),
                        _ => "unknown trigger".to_owned(),
                    }
                })
                .collect();
            inputs = s
                .inputs
                .iter()
                .map(|(name, input)| ScriptInputInfo {
                    name: name.clone(),
                    description: input.description.clone(),
                    default: input.default.clone(),
                    required: input.required,
                })
                .collect();
            let used = expand::placeholders(&s.prompt);
            uses_file = used.contains(&"file");
            uses_selection = used.contains(&"selection");
            (s.file, s.description, Some(s.harness), triggers, Vec::new())
        }
        Err(i) => {
            let errors = i.errors.iter().map(ToString::to_string).collect();
            (i.file, None, i.harness, Vec::new(), errors)
        }
    };
    let file_name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let directory = if gh_aw {
        GH_AW_WORKFLOWS
    } else {
        PROJECT_SCRIPTS
    };
    ScriptInfo {
        path: format!("{directory}/{file_name}"),
        file_name,
        name,
        description,
        harness,
        triggers,
        sha256,
        errors,
        inputs,
        uses_file,
        uses_selection,
        gh_aw,
        notices,
        needs_event,
    }
}

/// The scripts of `.agents/scripts/` and the gh-aw workflows of `.github/workflows/` of `root`,
/// the scripts first, each sorted by file name.
pub(crate) fn listing(root: &Path) -> ScriptListing {
    let scripts_dir = root.join(PROJECT_SCRIPTS);
    let mut out = ScriptListing {
        root: text(root),
        dir_exists: scripts_dir.is_dir(),
        ..ScriptListing::default()
    };
    // `list_root` marks a name that a script and a workflow share as invalid in both.
    match dir::list_root(Some(root), None) {
        Ok(entries) => {
            let mut scripts: Vec<ScriptInfo> = entries
                .into_iter()
                .map(|e| {
                    let file = match &e.script {
                        Ok(s) => s.file.clone(),
                        Err(i) => i.file.clone(),
                    };
                    // A file that cannot be read matches no stored hash.
                    let sha = std::fs::read(&file).map(sha256_hex).unwrap_or_default();
                    info(e.script, sha)
                })
                .collect();
            scripts.sort_by(|a, b| (a.gh_aw, &a.file_name).cmp(&(b.gh_aw, &b.file_name)));
            out.scripts = scripts;
        }
        Err(e) => out.errors.push(e.to_string()),
    }
    out
}

/// `scripts.list`: the project scripts of a space's repository; starts the watch of the root and
/// stops those of roots that are no longer a space's.
fn list(shared: &Arc<Shared>, params: ScriptsList) -> ApiResult {
    let root = space_root(shared, &params.root)?;
    let roots: HashSet<PathBuf> = space_roots(shared).into_iter().collect();
    {
        let mut watches = lock(&shared.scripts.watches);
        watches.retain(|r, _| roots.contains(r));
        if !watches.contains_key(&root) {
            let weak = Arc::downgrade(shared);
            let name = text(&root);
            let dirs = [root.join(PROJECT_SCRIPTS), root.join(GH_AW_WORKFLOWS)];
            let handle = script_watch::watch(&dirs, move || {
                if let Some(shared) = weak.upgrade() {
                    // Under the lock, as every publish.
                    let _inner = lock(&shared.inner);
                    shared.publish(Event::ScriptsChanged { root: name.clone() });
                }
            });
            if let Some(handle) = handle {
                watches.insert(root.clone(), handle);
            }
        }
    }
    Ok(json!(listing(&root)))
}

/// `scripts.read`: one read of a script file, with what the library says about it, and the
/// runner of this machine.
fn read(params: ScriptsRead, shared: &Shared) -> ApiResult {
    let root = space_root(shared, &params.root)?;
    let file = script_file(&root, &params.path)?;
    let bytes = std::fs::read(&file).map_err(|e| invalid(format!("{}: {e}", params.path)))?;
    let sha = sha256_hex(&bytes);
    let loaded = dir::load_bytes(&file, bytes.clone())
        .map_err(|e| invalid(format!("{}: {e}", params.path)))?;
    let content = String::from_utf8_lossy(&bytes);
    let (frontmatter, prompt) = match format::split_frontmatter(&content) {
        Ok((f, p)) => (f.to_owned(), p.to_owned()),
        Err(_) => (String::new(), content.clone().into_owned()),
    };
    Ok(json!(ScriptReadResult {
        root: text(&root),
        frontmatter,
        prompt,
        script: info(loaded, sha),
        runner: script_runner::locate(proto::CHANNEL).ok().map(|p| text(&p)),
    }))
}

#[cfg(test)]
#[path = "scripts_tests.rs"]
mod tests;
