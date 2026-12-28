//! The app side of "start a task": the plan itself is `poimen_core::task_start`; opening the tab
//! of a mode without a worktree needs the `Backend`.

use crate::backend::TerminalBackend;
pub use poimen_core::task_start::*;

/// Opens the tab `name` in the space at `dir` and runs `command` in it.
pub fn start_tab(
    backend: &dyn TerminalBackend,
    space_id: &str,
    dir: &str,
    name: &str,
    command: &str,
) -> Result<(), String> {
    crate::project::start_tab(backend, space_id, dir, name, command)
}

/// Opens the tab `name` in a space and runs `command` in it (a task mode without a worktree).
/// The command comes from the webview (already expanded by `task_plan`) because the frontend is
/// the only caller; like the `command` of `create_space` it is not a surface for other clients.
#[tauri::command]
pub async fn task_tab(
    backend: tauri::State<'_, crate::Shared>,
    space_id: String,
    dir: String,
    name: String,
    command: String,
) -> Result<(), String> {
    crate::on_backend(backend.inner(), move |b| {
        start_tab(b, &space_id, &dir, &name, &command)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend_fake::FakeBackend;

    #[test]
    fn the_tab_is_created_named_and_typed_into() {
        let fake = FakeBackend::default();
        start_tab(&fake, "w1", "/work/app", "#12 plain", "sh -c 'x'").unwrap();
        let calls = fake.calls();
        assert!(calls[0].starts_with("create_terminal w1"), "{calls:?}");
        assert!(calls[1].contains("#12 plain"), "{calls:?}");
        assert!(calls[2].contains("sh -c 'x'"), "{calls:?}");
    }

    #[test]
    fn a_failing_tab_step_is_reported() {
        let fake = FakeBackend::default();
        fake.fail_on("create_terminal");
        assert_eq!(
            start_tab(&fake, "w1", "/work/app", "t", "c"),
            Err("boom".into())
        );
    }
}
