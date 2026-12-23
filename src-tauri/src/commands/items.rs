//! The commands of an item link (`poimen://task?…`): read the text, then read what the dialog
//! shows. Neither writes, fetches or starts anything.

use tauri::State;

use poimen_core::github::GhError;
use poimen_core::item_link::{self, Target};
use poimen_core::item_preview::{self, Preview};
use poimen_core::{repos, source_roots};

use crate::commands::settings::get_settings;
use crate::worktree_commands::task_modes;
use crate::{GithubClient, home_dir};

/// The item `text` names; the error is why it is no such link.
#[tauri::command]
pub(crate) fn item_link_parse(text: String) -> Result<Target, String> {
    item_link::parse(&text)
}

/// The item of `target` as GitHub has it, its clone on this machine and the agent "Open" starts.
#[tauri::command]
pub(crate) async fn item_preview(
    client: State<'_, GithubClient>,
    target: Target,
) -> Result<Preview, GhError> {
    let client = client.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let item = item_preview::read(&client, &target)?;
        let home = home_dir();
        let place = item_preview::place(
            home.as_deref(),
            &repos::user_repos_dir(home.as_deref()),
            &source_roots::user_roots(home.as_deref()),
            &item.repo,
        );
        let settings = get_settings();
        // Without a clone there is no project file that could change the user's task modes.
        let clone = place.as_ref().ok().filter(|p| p.problem.is_none());
        let modes = clone.map_or(settings.tasks, |p| task_modes(&p.dir).modes);
        let start = item_preview::start(&modes, &settings.harnesses, &settings.sandbox, &target);
        Ok(item_preview::preview(&target, item, place, start))
    })
    .await
    .map_err(|e| GhError::Other {
        message: e.to_string(),
    })?
}
