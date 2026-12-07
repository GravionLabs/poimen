//! "New bot…" (#1841, ADR 0036): the bot home is made by `poimen_core::bots`; here it gets what only
//! the app knows (the home directory, the runner's configuration) and loses any trust the config
//! still held for its script, so the trust dialog decides whether it runs. Nothing is trusted here.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::scripts::edit::{Place, Places, resync};
use agent_scripts::dir;
use poimen_core::bots::{self, Refusal, Reserved};
use poimen_core::script_trust::forget_script;
use serde::{Deserialize, Serialize};

/// The fields of the dialog.
#[derive(Debug, Clone, Deserialize)]
pub struct NewBot {
    pub parent: String,
    pub name: String,
    pub identity: String,
    pub cron: String,
    pub timezone: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BotHome {
    pub dir: String,
    /// The file name of its script in `.agents/scripts/`.
    pub file: String,
}

fn create(bot: &NewBot, home: &Path, reserved: &Reserved) -> Result<BotHome, Refusal> {
    // A bot removed by hand leaves its trust behind: a new one at the same place starts without it.
    // Forgotten before the home is written, so a config that cannot be written leaves nothing. The
    // key is the target itself: it is no repository yet, so `project_root` would find an outer one.
    let forget = |target: &Path| {
        forget_script(
            home,
            &target.to_string_lossy(),
            &bots::script_file(&bot.name),
        )
    };
    let made = bots::create_with(
        Path::new(&bot.parent),
        &bot.name,
        &bot.identity,
        &bot.cron,
        &bot.timezone,
        reserved,
        OsStr::new("git"),
        forget,
    )?;
    Ok(BotHome {
        dir: made.to_string_lossy().into_owned(),
        file: format!("{}.md", bot.name),
    })
}

fn home() -> Result<PathBuf, String> {
    crate::home_dir().ok_or_else(|| "the home directory is not known (HOME or USERPROFILE)".into())
}

/// The home directory, for the default parent `~/poimen-bots` of the dialog. Read only.
#[tauri::command]
pub async fn bots_home_dir() -> Result<String, String> {
    home().map(|h| h.to_string_lossy().into_owned())
}

/// Creates the bot home `<parent>/<name>`; a refusal says why nothing was written and which input
/// it is about.
#[tauri::command]
pub async fn bots_create(bot: NewBot) -> Result<BotHome, Refusal> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut reserved = Reserved::of_user();
        reserved.config.extend(dir::user_config_dir());
        let home = home()?;
        let made = create(&bot, &home, &reserved)?;
        // An earlier bot at this place may have left its schedule registered.
        let places = Places::new(Some(Path::new(&made.dir)), None);
        resync(&places, &home, Place::Project, &made.file);
        Ok(made)
    })
    .await
    .map_err(|e| Refusal::from(e.to_string()))?
}

#[cfg(test)]
#[path = "bots_tests.rs"]
mod tests;
