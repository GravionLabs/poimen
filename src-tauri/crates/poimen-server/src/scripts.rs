//! `scripts.list` and `scripts.read` (#1097, ADR 0019 "poimen as a host"): the project scripts of
//! the repositories of this server's spaces, read with the `agent-scripts` library (no parser of
//! our own), so the app can list and run the scripts of a space on this machine. Only a root of a
//! space's directory is read, and only files directly in its `.agents/scripts/`. A listed root is
//! watched: a change of a file there publishes `scripts.changed`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use agent_scripts::dir::{self, Loaded, PROJECT_SCRIPTS};
use agent_scripts::{expand, format};
use poimen_core::github_triggers;
use poimen_core::script_runner;
use poimen_core::script_watch::{self, Handle};
use poimen_core::trust::sha256_hex;
use poimen_protocol::{
    self as proto, ErrorCode, Event, Request, ScriptInfo, ScriptInputInfo, ScriptListing,
    ScriptReadResult, ScriptsList, ScriptsRead,
};
use serde_json::json;

use crate::{ApiResult, Shared, lock, parsed};

/// The running watches of `.agents/scripts/`, by repository root.
#[derive(Default)]
pub(crate) struct Watches(Mutex<HashMap<PathBuf, Handle>>);

/// The `scripts.*` methods.
pub(crate) fn dispatch(shared: &Arc<Shared>, request: &Request) -> ApiResult {
    match request.method.as_str() {
        "scripts.list" => list(shared, parsed(request)?),
        "scripts.read" => read(parsed(request)?, shared),
        other => Err((ErrorCode::UnknownMethod, format!("unknown method {other}"))),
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

/// The file `path` (`.agents/scripts/<file>.md`) of `root`; anything else, and a file whose link
/// leads out of that directory, is refused.
fn script_file(root: &Path, path: &str) -> Result<PathBuf, (ErrorCode, String)> {
    let refused = || invalid(format!("{path} is not a file of {PROJECT_SCRIPTS}/"));
    let name = path
        .strip_prefix(PROJECT_SCRIPTS)
        .and_then(|rest| rest.strip_prefix('/'))
        .filter(|n| n.ends_with(".md") && !n.contains(['/', '\\', '\0']) && *n != ".md")
        .ok_or_else(refused)?;
    let scripts = root.join(PROJECT_SCRIPTS);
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
    ScriptInfo {
        path: format!("{PROJECT_SCRIPTS}/{file_name}"),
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
    }
}

/// The scripts of `.agents/scripts/` of `root`, sorted by file name.
pub(crate) fn listing(root: &Path) -> ScriptListing {
    let scripts_dir = root.join(PROJECT_SCRIPTS);
    let mut out = ScriptListing {
        root: text(root),
        dir_exists: scripts_dir.is_dir(),
        ..ScriptListing::default()
    };
    match dir::scan(&scripts_dir) {
        Ok(loaded) => {
            out.scripts = loaded
                .into_iter()
                .map(|l| {
                    let file = match &l {
                        Ok(s) => s.file.clone(),
                        Err(i) => i.file.clone(),
                    };
                    // A file that cannot be read matches no stored hash.
                    let sha = std::fs::read(&file).map(sha256_hex).unwrap_or_default();
                    info(l, sha)
                })
                .collect();
        }
        Err(e) => out.errors.push(format!("{}: {e}", scripts_dir.display())),
    }
    out
}

/// `scripts.list`: the project scripts of a space's repository; starts the watch of the root and
/// stops those of roots that are no longer a space's.
fn list(shared: &Arc<Shared>, params: ScriptsList) -> ApiResult {
    let root = space_root(shared, &params.root)?;
    let roots: HashSet<PathBuf> = space_roots(shared).into_iter().collect();
    {
        let mut watches = lock(&shared.script_watches.0);
        watches.retain(|r, _| roots.contains(r));
        if !watches.contains_key(&root) {
            let weak = Arc::downgrade(shared);
            let name = text(&root);
            let handle = script_watch::watch(&[root.join(PROJECT_SCRIPTS)], move || {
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
