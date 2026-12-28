//! The bodies of `create_space` and `machine_create_space`, against any backend.

use tauri::State;

use crate::backend::{self, SpaceBackend};
use crate::{Shared, SharedMachines, home_dir, on_backend, spaces, trust};

/// The lane id a started task's space begins in (#1605): the `start` lane of the user's board
/// lanes when `start` is true, else none (a space made any other way has no status).
fn start_lane_if(start: Option<bool>, home: Option<&std::path::Path>) -> Option<String> {
    if start == Some(true) {
        poimen_core::board_lanes::start_lane_of_home(home)
    } else {
        None
    }
}

/// Creates a space for a directory and focuses it; when a space for the directory exists (a pane
/// exactly in it, else one labelled with its name whose panes report no other directory) that one
/// is focused.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn create_space(
    backend: State<'_, Shared>,
    cwd: String,
    label: Option<String>,
    decision: Option<trust::Decision>,
    command: Option<String>,
    env: Option<std::collections::BTreeMap<String, String>>,
    issue: Option<poimen_client::protocol::SpaceIssue>,
    start: Option<bool>,
    repos: Option<Vec<poimen_client::protocol::SpaceRepo>>,
) -> Result<spaces::SpaceOutcome, String> {
    on_backend(backend.inner(), move |b| {
        let lane = start_lane_if(start, home_dir().as_deref());
        create_space_with(
            b,
            home_dir().as_deref(),
            &cwd,
            label.as_deref(),
            decision,
            command.as_deref(),
            spaces::NewSpace::of(&env, &issue)
                .in_lane(lane.as_deref())
                .with_repos(repos.as_deref().unwrap_or_default()),
        )
    })
    .await
}

/// Creates the space of a task on a machine, or focuses its existing space for `cwd`.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn machine_create_space(
    machines: State<'_, SharedMachines>,
    name: String,
    cwd: String,
    label: Option<String>,
    command: Option<String>,
    env: Option<std::collections::BTreeMap<String, String>>,
    issue: Option<poimen_client::protocol::SpaceIssue>,
    start: Option<bool>,
) -> Result<spaces::SpaceOutcome, String> {
    let backend: Shared = machines.backend(&name)?;
    on_backend(&backend, move |b| {
        // The lanes are this app's, also for a space on a machine (ADR 0028).
        let lane = start_lane_if(start, home_dir().as_deref());
        remote_create_space(
            b,
            &cwd,
            label.as_deref().unwrap_or_default(),
            command.as_deref(),
            spaces::NewSpace::of(&env, &issue).in_lane(lane.as_deref()),
        )
    })
    .await
}

/// The body of `create_space`, against any backend. `root_command` replaces the command of the
/// layout's root pane in a new space (a task's command); an existing space runs nothing.
/// poimen-server resolves and builds the layout itself and answers the trust question.
pub(crate) fn create_space_with(
    backend: &dyn SpaceBackend,
    home: Option<&std::path::Path>,
    cwd: &str,
    label: Option<&str>,
    decision: Option<trust::Decision>,
    root_command: Option<&str>,
    new: spaces::NewSpace<'_>,
) -> Result<spaces::SpaceOutcome, String> {
    let dir = spaces::resolve_dir(cwd, home)?;
    let snapshot = backend.snapshot()?;
    if let Some(space_id) = spaces::find_space(&dir, &snapshot) {
        backend.focus_space(&space_id)?;
        return Ok(spaces::SpaceOutcome {
            space_id,
            created: false,
            warnings: Vec::new(),
            setup_started: false,
            trust: None,
        });
    }
    let label = spaces::space_label(&dir, label.unwrap_or_default(), home, &snapshot.spaces);
    let request = backend::LayoutRequest {
        cwd: &dir,
        label: &label,
        decision: decision.as_ref(),
        command: root_command,
        env: new.env,
        issue: new.issue,
        status: new.status,
        repos: new.repos,
    };
    if let Some(result) = backend.create_space_with_layout(request) {
        return match result? {
            backend::LaidOut::Trust(request) => Ok(spaces::SpaceOutcome {
                space_id: String::new(),
                created: false,
                warnings: Vec::new(),
                setup_started: false,
                trust: Some(request),
            }),
            backend::LaidOut::Created {
                space_id,
                warnings,
                setup_started,
            } => {
                backend.focus_space(&space_id)?;
                Ok(spaces::SpaceOutcome {
                    space_id,
                    created: true,
                    warnings,
                    setup_started,
                    trust: None,
                })
            }
        };
    }
    Err("this backend cannot build a layout".into())
}

/// The body of `machine_create_space`, against the backend of a machine. `cwd` is a path on that
/// machine, so it is not checked here: an existing space for it is focused and nothing is created;
/// else the server builds the layout. A project file that needs trust is an error (the dialog
/// shows the local file only).
pub(crate) fn remote_create_space(
    backend: &dyn SpaceBackend,
    cwd: &str,
    label: &str,
    command: Option<&str>,
    new: spaces::NewSpace<'_>,
) -> Result<spaces::SpaceOutcome, String> {
    let snapshot = backend.snapshot()?;
    let outcome = |space_id: String, created: bool, warnings, setup_started| spaces::SpaceOutcome {
        space_id,
        created,
        warnings,
        setup_started,
        trust: None,
    };
    if let Some(id) = spaces::find_space(cwd, &snapshot) {
        backend.focus_space(&id)?;
        return Ok(outcome(id, false, Vec::new(), false));
    }
    let request = backend::LayoutRequest {
        cwd,
        label,
        decision: None,
        command,
        env: new.env,
        issue: new.issue,
        status: new.status,
        repos: new.repos,
    };
    match backend.create_space_with_layout(request) {
        None => Err("the machine's server cannot build a layout".into()),
        Some(result) => match result? {
            backend::LaidOut::Trust(_) => Err(
                "the project file of this repository is not trusted on the machine; \
                 open the repository there once to trust it"
                    .into(),
            ),
            backend::LaidOut::Created {
                space_id,
                warnings,
                setup_started,
            } => {
                backend.focus_space(&space_id)?;
                Ok(outcome(space_id, true, warnings, setup_started))
            }
        },
    }
}

/// `new`, an id returned by a backend, in the form of `origin`, the id the request addressed.
pub fn qualify_like(origin: &str, new: String) -> String {
    match crate::machines::split_id(origin).0 {
        Some(machine) => format!("{machine}::{new}"),
        None => new,
    }
}
