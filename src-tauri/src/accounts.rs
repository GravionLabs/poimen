//! Adding and removing an account of an agent CLI from the settings (ADR 0031, #1602): "Add
//! account" creates the configuration directory, installs poimen's hooks into it and writes the
//! account; removing one takes poimen's hooks out of the directory and drops the entry. The
//! directory itself, and the login the CLI keeps there, are never deleted or read.

use std::path::{Path, PathBuf};

use poimen_core::accounts::{self, Account};
use serde::Serialize;
use serde_json::Value;
use tauri::State;

use crate::Shared;
use crate::hooks::{self, AccountDir, Exec, SystemExec};
use crate::{home_dir, on_backend};

/// The answer of `account_add`: the directory as a path, for the login pane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AddedAccount {
    pub dir: PathBuf,
}

fn config_root(home: &Path) -> Result<Value, String> {
    match std::fs::read_to_string(poimen_core::settings::config_path(home)) {
        Ok(text) if text.trim().is_empty() => Ok(Value::Null),
        Ok(text) => poimen_core::jsonc::from_str(&text).map_err(|e| format!("config.json: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Value::Null),
        Err(e) => Err(format!("cannot read config.json: {e}")),
    }
}

fn account_dir(account: &Account, home: &Path) -> AccountDir {
    AccountDir {
        agent: account.agent.clone(),
        name: account.name.clone(),
        dir: accounts::dir_path(account, home),
    }
}

/// Checks the account, creates its directory, installs poimen's hooks into it and then writes the
/// account to the settings. A failed step writes no account; a directory that exists is used as
/// it is.
pub fn add(
    exec: &impl Exec,
    home: &Path,
    agent: &str,
    name: &str,
    dir: &str,
) -> Result<AddedAccount, String> {
    let account = accounts::check_new(&config_root(home)?, agent, name, dir)?;
    let target = account_dir(&account, home);
    std::fs::create_dir_all(&target.dir)
        .map_err(|e| format!("cannot create {}: {e}", target.dir.display()))?;
    hooks::install_account(exec, &target)?;
    poimen_core::settings::save_with(home, |text| accounts::add_text(text, &account))?;
    Ok(AddedAccount { dir: target.dir })
}

/// Removes poimen's hooks from the directory of the account and then the account from the
/// settings. The directory and its login stay; a failed uninstall keeps the account.
pub fn remove(exec: &impl Exec, home: &Path, agent: &str, name: &str) -> Result<(), String> {
    let found = accounts::from_root(&config_root(home)?, &mut Vec::new())
        .into_iter()
        .find(|a| a.agent == agent && a.name == name)
        .ok_or_else(|| format!("there is no {agent} account {name} in the settings"))?;
    let target = account_dir(&found, home);
    if target.dir.is_dir() {
        hooks::uninstall_account(exec, &target)?;
    }
    poimen_core::settings::save_with(home, |text| accounts::remove_text(text, agent, name))
}

/// "Add account" of the settings: see [`add`].
#[tauri::command]
pub async fn account_add(agent: String, name: String, dir: String) -> Result<AddedAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let home = home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
        add(&SystemExec, &home, &agent, &name, &dir)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// "Remove" of an account in the settings: see [`remove`].
#[tauri::command]
pub async fn account_remove(agent: String, name: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let home = home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
        remove(&SystemExec, &home, &agent, &name)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Runs the agent CLI of the account in a shell terminal of the local server, with the account's
/// directory in the harness variable (`CLAUDE_CONFIG_DIR`), so the user logs in there. poimen
/// types the command line and reads nothing back: the CLI keeps the login in its directory.
#[tauri::command]
pub async fn account_login(
    backend: State<'_, Shared>,
    terminal_id: String,
    agent: String,
    name: String,
) -> Result<(), String> {
    on_backend(backend.inner(), move |b| {
        let client = b
            .agent_client()
            .ok_or("this backend cannot start an agent with an account")?;
        let env = client
            .set_account(&terminal_id, &agent, Some(&name))
            .map_err(|e| e.to_string())?;
        let started = client.start_unreported_in(&terminal_id, &env, &agent, &[]);
        if started.is_err() {
            // Nothing runs: an agent typed later by hand must not get the account.
            let _ = client.set_account(&terminal_id, &agent, None);
        }
        started.map(drop).map_err(|e| e.to_string())
    })
    .await
}

#[cfg(test)]
#[path = "accounts_tests.rs"]
mod tests;
