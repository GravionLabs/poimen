//! The bodies of `create_space` and `machine_create_space`, against any backend.

use crate::backend::{self, Backend};
use crate::{spaces, trust};

/// The body of `create_space`, against any backend. `root_command` replaces the command of the
/// layout's root pane in a new space (a task's command); an existing space runs nothing.
/// poimen-server resolves and builds the layout itself and answers the trust question.
pub(crate) fn create_space_with(
    backend: &dyn Backend,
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
    backend: &dyn Backend,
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
