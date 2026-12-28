//! The space commands: close, template, rebuild, project file, directories, default layout.

use tauri::State;

use poimen_core::{git, gui_path, harness, templates, trust};

use crate::backend::{self, SpaceBackend};
use crate::commands::settings::get_settings;
use crate::{Shared, SharedMachines, home_dir, layout, machines, on_backend, on_routed};
use crate::{project, project_edit, settings, spaces, worktree};

/// Closes a space with all its panes; only on an explicit user action (the UI confirms first when
/// it has panes). Afterwards `focus`, the neighbouring space, is focused on a best-effort basis; a
/// failing close leaves the space untouched and returns the backend's error.
#[tauri::command]
pub(crate) async fn space_close(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    space_id: String,
    focus: Option<String>,
) -> Result<(), String> {
    // The neighbour to focus afterwards counts only on the same backend.
    let machine = machines::split_id(&space_id).0.map(str::to_owned);
    let focus =
        focus.filter(|id| !id.is_empty() && machines::split_id(id).0.map(str::to_owned) == machine);
    on_routed(
        backend.inner(),
        machines.inner(),
        &space_id,
        move |b, id| {
            b.close_space(id)?;
            if let Some(next) = focus {
                let _ = b.focus_space(machines::split_id(&next).1);
            }
            Ok(())
        },
    )
    .await
}

/// The space template that applies to `dir`; `origin` is read only when a template matches by
/// remote.
pub(crate) fn template_for<'a>(
    dir: &str,
    user: &'a settings::Settings,
    home: Option<&std::path::Path>,
) -> Option<&'a templates::Template> {
    poimen_core::space_layout::template_for(dir, &user.space_templates, home)
}

/// The template a new space for a directory would use, for the new-space dialog.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub(crate) struct TemplateHint {
    name: String,
    agent: String,
    /// The default template (no `match`), which the dialog says.
    default: bool,
}

pub(crate) fn resolve_space_template_with(
    home: Option<&std::path::Path>,
    cwd: &str,
) -> Option<TemplateHint> {
    let dir = spaces::resolve_dir(cwd, home).ok()?;
    let user = settings::load(home?);
    template_for(&dir, &user, home).map(|t| TemplateHint {
        name: t.name.clone(),
        agent: t.agent.clone(),
        default: t.dir.is_none() && t.remote.is_none(),
    })
}

/// The space template that applies to `cwd` (read-only; the rules of `create_space`), or `None`
/// for the default.
#[tauri::command]
pub(crate) async fn resolve_space_template(cwd: String) -> Option<TemplateHint> {
    tauri::async_runtime::spawn_blocking(move || {
        resolve_space_template_with(home_dir().as_deref(), &cwd)
    })
    .await
    .ok()
    .flatten()
}

/// The template's agent command and the user layout (ADR 0011: the template's inline layout or the
/// one it names, else `spaces.layout`) for a space of `dir`, with the warnings. Used by
/// `rebuild_space`, which only needs them to tell what would need consent.
pub(crate) fn layout_inputs(
    dir: &str,
    home: Option<&std::path::Path>,
) -> (Option<String>, Option<layout::TabLayout>, Vec<String>) {
    let Some(home) = home else {
        return (None, None, Vec::new());
    };
    let user = poimen_core::space_layout::UserSpaces::load(home);
    let path = std::sync::OnceLock::new();
    poimen_core::space_layout::inputs(dir, &user, Some(home), |p| {
        gui_path::resolve_program(p, path.get_or_init(gui_path::child_path)).is_some()
    })
}

/// The layout a new space gets from the already read project `sources` (the precedence of
/// [`build_layout`]) with the resolution warnings; `Err` when none could be resolved.
pub(crate) fn plan_layout(
    sources: &trust::Sources,
    user_layout: Option<&layout::TabLayout>,
    allow_project_commands: bool,
    root_command: Option<&str>,
    agent_command: Option<&str>,
) -> Result<(layout::TabLayout, Vec<String>), String> {
    poimen_core::space_layout::plan(
        sources,
        user_layout,
        allow_project_commands,
        root_command,
        agent_command,
    )
}

/// What `rebuild_space` did with a space (wire shape, tagged by `state`).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(crate) enum RebuildOutcome {
    /// The layout was built again (and the setup started, when allowed).
    Rebuilt {
        warnings: Vec<String>,
        setup_started: bool,
    },
    /// Something needs the user's go first (an agent pane, the setup, an untrusted project file);
    /// nothing was created.
    Consent { reasons: Vec<String> },
    /// A confirmed rebuild found the project file untrusted; nothing was created.
    Trust { request: trust::TrustRequest },
    /// The space has no directory or the directory is gone; nothing was created.
    Missing { reason: String },
    /// The space has terminals or no longer exists; nothing to do.
    NotEmpty,
}

/// Rebuilds the layout of a space without terminals (after a server restart: spaces persist,
/// terminals do not) in the space's own directory, through the path of `create_space`: the
/// layout is resolved again (project file > template > `spaces.layout` > default), the project
/// file goes through `trust::gate` and the setup runs only when allowed. poimen-server
/// (`Backend::apply_layout`) gets the confirmed rebuild and the trust answer and stores the
/// trust. Unconfirmed, it builds
/// only when nothing needs consent (no agent pane, no setup, nothing to trust); otherwise it
/// answers `Consent` and creates nothing. A space with terminals is left alone.
pub(crate) fn rebuild_space_with(
    backend: &dyn SpaceBackend,
    home: Option<&std::path::Path>,
    space_id: &str,
    decision: Option<trust::Decision>,
    confirmed: bool,
) -> Result<RebuildOutcome, String> {
    let snapshot = backend.snapshot()?;
    let Some(space) = snapshot.spaces.iter().find(|s| s.space_id == space_id) else {
        return Ok(RebuildOutcome::NotEmpty);
    };
    if snapshot.terminals_of(space_id).next().is_some() {
        return Ok(RebuildOutcome::NotEmpty);
    }
    let cwd = space.cwd.as_deref().unwrap_or_default().trim();
    if cwd.is_empty() {
        return Ok(RebuildOutcome::Missing {
            reason: "the space has no directory".into(),
        });
    }
    let Ok(dir) = spaces::resolve_dir(cwd, home) else {
        return Ok(RebuildOutcome::Missing {
            reason: format!("the directory {cwd} no longer exists"),
        });
    };
    let root = git::toplevel(&dir).unwrap_or_else(|| dir.clone());
    let sources = trust::Sources::read(&root);
    let user = home.map(settings::load);
    let trusted = user
        .as_ref()
        .map(|s| s.trusted_projects.clone())
        .unwrap_or_default();
    // Nothing is stored here: the server stores the trust on its own.
    let allow = match trust::gate(&sources, &trusted, decision.as_ref()) {
        trust::Gate::Ask(_) if !confirmed => {
            return Ok(RebuildOutcome::Consent {
                reasons: vec!["the project file is not trusted yet".into()],
            });
        }
        trust::Gate::Ask(_) | trust::Gate::Strip => false,
        trust::Gate::Run { .. } => true,
    };
    let plan = || {
        let (agent_command, user_layout, warnings) = layout_inputs(&dir, home);
        let planned = plan_layout(
            &sources,
            user_layout.as_ref(),
            allow,
            None,
            agent_command.as_deref(),
        );
        (planned, warnings)
    };
    if !confirmed {
        let harnesses = user
            .as_ref()
            .map(|s| s.harnesses.clone())
            .unwrap_or_else(harness::default_harnesses);
        let setup = allow.then(|| project::setup_of(sources.refs().0)).flatten();
        let (planned, _) = plan();
        let layout = planned.as_ref().ok().map(|(l, _)| l);
        let reasons = spaces::consent_reasons(layout, &harnesses, setup.as_deref());
        if !reasons.is_empty() {
            return Ok(RebuildOutcome::Consent { reasons });
        }
    }
    // poimen-server resolves the layout again, answers the trust question itself and builds the
    // tabs into the space (`space.apply_layout`).
    let request = backend::ApplyRequest {
        space_id,
        cwd: &dir,
        preset: None,
        decision: decision.as_ref(),
    };
    if let Some(result) = backend.apply_layout(request) {
        return Ok(match result? {
            backend::LaidOut::Trust(request) => RebuildOutcome::Trust { request },
            backend::LaidOut::Created {
                warnings,
                setup_started,
                ..
            } => RebuildOutcome::Rebuilt {
                warnings,
                setup_started,
            },
        });
    }
    Err("this backend cannot build a layout".into())
}

/// Rebuilds the layout of a space without terminals (see [`rebuild_space_with`]); `confirmed` is
/// the user's "Rebuild", `decision` the answer of the trust dialog.
#[tauri::command]
pub(crate) async fn rebuild_space(
    backend: State<'_, Shared>,
    space_id: String,
    decision: Option<trust::Decision>,
    confirmed: bool,
) -> Result<RebuildOutcome, String> {
    on_backend(backend.inner(), move |b| {
        rebuild_space_with(b, home_dir().as_deref(), &space_id, decision, confirmed)
    })
    .await
}

/// The project file `.poimen/config.json` of the repository containing `dir`, with warnings.
#[tauri::command]
pub(crate) async fn project_config(dir: String) -> Result<project::Loaded, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = git::toplevel(&dir).unwrap_or(dir);
        project::load(&root)
    })
    .await
    .map_err(|e| e.to_string())
}

/// The text of the project file of the repository containing `dir`, for the space overview.
#[tauri::command]
pub(crate) async fn project_file(dir: String) -> Result<project_edit::ProjectFile, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = git::toplevel(&dir).unwrap_or(dir);
        project_edit::read(&root)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Merges `patch` (`layout`, `setup`, `teardown`) into the project file; the new content goes
/// through `trust::gate` first (an untrusted hash answers with the request, nothing written).
#[tauri::command]
pub(crate) async fn project_save(
    dir: String,
    patch: serde_json::Value,
    decision: Option<trust::Decision>,
) -> Result<project_edit::SaveOutcome, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = git::toplevel(&dir).unwrap_or(dir);
        let trusted = get_settings().trusted_projects;
        let outcome = project_edit::save(&root, &patch, &trusted, decision.as_ref())?;
        if let Some(hash) = &outcome.store {
            let home = home_dir().ok_or("the home directory is not known")?;
            settings::trust_project(&home, &root, hash)?;
        }
        Ok(outcome)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Directories matching a typed path, for the completion of path fields.
#[tauri::command]
pub(crate) async fn list_dirs(input: String) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        spaces::list_dirs(&input, home_dir().as_deref(), 50)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Runs the `teardown` of the project file of the repository of `dir` in `dir` (the worktree of
/// the focused space), when the project file is trusted. A user action (palette entry).
#[tauri::command]
pub(crate) async fn project_teardown(dir: String) -> Result<project::TeardownReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = worktree::main_worktree(std::path::Path::new(&dir))?;
        let sources = trust::Sources::read(&root.to_string_lossy());
        let plan = project::teardown_plan(&sources, &get_settings().trusted_projects);
        let top = worktree::toplevel(std::path::Path::new(&dir))?;
        project::teardown_now(&project::SystemRunner, &plan, &top)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The default pane layout of a new space (the first-start seeding for the installed agents),
/// shown by the settings view as the "Default" layout.
#[tauri::command]
pub(crate) fn default_spaces_layout() -> layout::Layout {
    let path = gui_path::child_path();
    templates::seeded(|p| gui_path::resolve_program(p, &path).is_some()).0
}

/// Writes the first-start defaults (`spaces.layout` and the default space template) when the
/// config has neither key; `true` when it wrote them. Called once by the app (the UI state
/// remembers that it ran).
#[tauri::command]
pub(crate) fn seed_space_defaults() -> Result<bool, String> {
    let home = home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    let path = gui_path::child_path();
    let (layout, templates) =
        templates::seed_values(|p| gui_path::resolve_program(p, &path).is_some());
    settings::seed_defaults(&home, &layout, &templates)
}

#[cfg(test)]
#[path = "spaces_tests.rs"]
mod tests;
