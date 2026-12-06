//! Agent hooks of the poimen backend: whether the agents of `HOOK_KINDS` (Claude Code, Copilot
//! CLI, Gemini CLI, opencode's plugin) call `poimen-server` for their status, and installing them. Both go through the bundled `poimen-server integration
//! status|install <agent>` (the same CLI a user can run by hand); this module never edits the
//! agents' settings files itself.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::gui_path;
use crate::poimen_server::{self, Runner, SystemRunner};

/// The agents `poimen-server integration` knows.
pub const AGENTS: [&str; 5] = poimen_protocol::HOOK_KINDS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum HookState {
    Installed,
    /// Some of the hook events are installed, not all.
    Partial,
    Missing,
    /// The CLI could not be run or answered something unknown.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HookStatus {
    pub agent: String,
    pub state: HookState,
    /// The `poimen mcp` entry in the agent's MCP config (#614); `None`: the agent has none, or
    /// there is no `poimen` binary to register.
    pub mcp: Option<HookState>,
    /// The account whose configuration directory this row is (ADR 0031, #1602); `None`: the
    /// agent's default directory.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

/// The configuration directory of an account of an agent with hooks (#1602).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountDir {
    pub agent: String,
    pub name: String,
    pub dir: PathBuf,
}

/// The settings file of the hooks inside the configuration directory `dir` of an account of
/// `agent`; `None` for an agent whose hooks do not live there (only Claude Code takes accounts).
pub fn account_settings(agent: &str, dir: &Path) -> Option<PathBuf> {
    (agent == "claude").then(|| dir.join("settings.json"))
}

/// The arguments of `integration <action> <agent> --settings <file>` for an account directory.
fn account_args<'a>(action: &'a str, agent: &'a str, file: &'a str) -> [&'a str; 5] {
    ["integration", action, agent, "--settings", file]
}

/// Runs `poimen-server integration <args>`; faked in tests.
pub trait Exec {
    fn run(&self, args: &[&str]) -> Result<String, String>;
}

/// Maps the output of `integration status` to a state.
pub fn parse_status(stdout: &str) -> HookState {
    // The first line is the hooks; `mcp: ...` follows it (see `parse_mcp`).
    let text = stdout.lines().next().unwrap_or("").trim();
    if text == "installed" {
        HookState::Installed
    } else if text == "not installed" {
        HookState::Missing
    } else if text.starts_with("partially installed") {
        HookState::Partial
    } else {
        HookState::Unknown
    }
}

/// The `mcp:` line of `integration status`: `installed` and `not installed` map to a state,
/// `unavailable` or no line (an agent without MCP) to `None`.
pub fn parse_mcp(stdout: &str) -> Option<HookState> {
    let line = stdout.lines().find_map(|l| l.trim().strip_prefix("mcp:"))?;
    match line.trim() {
        "installed" => Some(HookState::Installed),
        "not installed" => Some(HookState::Missing),
        "unavailable" => None,
        _ => Some(HookState::Unknown),
    }
}

/// The hook state of every agent in its default directory, then of every account directory.
pub fn status_all(exec: &impl Exec, accounts: &[AccountDir]) -> Vec<HookStatus> {
    let defaults = AGENTS.iter().map(|agent| {
        let out = exec.run(&["integration", "status", agent]);
        HookStatus {
            agent: (*agent).to_owned(),
            state: out.as_deref().map_or(HookState::Unknown, parse_status),
            mcp: out.as_deref().ok().and_then(parse_mcp),
            account: None,
        }
    });
    let accounts = accounts.iter().filter_map(|a| {
        let file = account_settings(&a.agent, &a.dir)?;
        let file = file.to_string_lossy();
        let out = exec.run(&account_args("status", &a.agent, &file));
        Some(HookStatus {
            agent: a.agent.clone(),
            state: out.as_deref().map_or(HookState::Unknown, parse_status),
            // The MCP entry of an account is not managed (`--settings` leaves it alone).
            mcp: None,
            account: Some(a.name.clone()),
        })
    });
    defaults.chain(accounts).collect()
}

/// Installs the hooks of `account` into its directory; nothing for an agent without hooks there.
pub fn install_account(exec: &impl Exec, account: &AccountDir) -> Result<(), String> {
    let Some(file) = account_settings(&account.agent, &account.dir) else {
        return Ok(());
    };
    exec.run(&account_args(
        "install",
        &account.agent,
        &file.to_string_lossy(),
    ))
    .map(|_| ())
}

/// Removes only poimen's hooks from the directory of `account`; the directory, its login and
/// every other setting stay.
pub fn uninstall_account(exec: &impl Exec, account: &AccountDir) -> Result<(), String> {
    let Some(file) = account_settings(&account.agent, &account.dir) else {
        return Ok(());
    };
    exec.run(&account_args(
        "uninstall",
        &account.agent,
        &file.to_string_lossy(),
    ))
    .map(|_| ())
}

/// The account directories of the user settings under `home`.
pub fn account_dirs(home: &Path) -> Vec<AccountDir> {
    crate::settings::load(home)
        .accounts
        .iter()
        .map(|a| AccountDir {
            agent: a.agent.clone(),
            name: a.name.clone(),
            dir: poimen_core::accounts::dir_path(a, home),
        })
        .collect()
}

/// Installs the hooks of `agent`; an unknown agent is refused before anything runs.
pub fn install(exec: &impl Exec, agent: &str) -> Result<(), String> {
    if !AGENTS.contains(&agent) {
        return Err(format!("unknown agent {agent}"));
    }
    exec.run(&["integration", "install", agent]).map(|_| ())
}

/// The bundled `poimen-server` (next to the app, else on the login-shell `PATH`). Inside a Linux
/// AppImage it runs the staged copy (as `poimen_server::SystemRunner` starts it) and has the
/// hooks call its stable link, not the mount of this run.
pub struct SystemExec;

/// Only `install` stages the server (the hooks it writes must call the stable link); a read-only
/// query like `status` runs the bundled binary as it is and changes no files.
fn staged_for(
    args: &[&str],
    program: &std::path::Path,
    prepare: impl FnOnce(&std::path::Path) -> Option<poimen_server::Staged>,
) -> Option<poimen_server::Staged> {
    let installs = args.get(1) == Some(&"install");
    (installs && !cfg!(windows))
        .then(|| prepare(program))
        .flatten()
}

impl Exec for SystemExec {
    fn run(&self, args: &[&str]) -> Result<String, String> {
        let program: PathBuf = SystemRunner::new()
            .resolve()
            .ok_or("`poimen-server` was not found next to poimen or on PATH")?;
        let staged = staged_for(args, &program, poimen_server::prepare_here);
        let mut command = match &staged {
            Some(staged) => {
                let mut command = gui_path::command(&staged.program);
                if let Some(exe) = &staged.hook_exe {
                    command.env(poimen_client::protocol::ENV_HOOK_EXE, exe);
                }
                command
            }
            None => gui_path::command(program),
        };
        command.args(args);
        // A GUI app on Windows already has the user's PATH (as in `backend.rs`).
        if !cfg!(windows) {
            command.env("PATH", gui_path::child_path());
        }
        let output = command.output().map_err(|e| e.to_string())?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
        }
    }
}

/// Whether the agents have the poimen hooks (`poimen-server integration status`), in their
/// default directories and in the directory of each account.
#[tauri::command]
pub async fn hooks_status() -> Result<Vec<HookStatus>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let accounts = crate::home_dir().map_or_else(Vec::new, |h| account_dirs(&h));
        status_all(&SystemExec, &accounts)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Installs the poimen hooks of one agent, or of one of its accounts (`account`, the name in the
/// settings); only on a user click.
#[tauri::command]
pub async fn hooks_install(agent: String, account: Option<String>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || match account {
        None => install(&SystemExec, &agent),
        Some(name) => {
            let home = crate::home_dir().ok_or("the home directory is not known")?;
            let found = account_dirs(&home)
                .into_iter()
                .find(|a| a.agent == agent && a.name == name)
                .ok_or_else(|| format!("there is no {agent} account {name} in the settings"))?;
            install_account(&SystemExec, &found)
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Fake {
        calls: RefCell<Vec<String>>,
        answer: Result<String, String>,
    }

    impl Exec for Fake {
        fn run(&self, args: &[&str]) -> Result<String, String> {
            self.calls.borrow_mut().push(args.join(" "));
            self.answer.clone()
        }
    }

    fn fake(answer: Result<&str, &str>) -> Fake {
        Fake {
            calls: RefCell::new(vec![]),
            answer: answer.map(str::to_owned).map_err(str::to_owned),
        }
    }

    #[test]
    fn parses_the_status_lines_of_the_cli() {
        assert_eq!(parse_status("installed\n"), HookState::Installed);
        assert_eq!(parse_status("not installed\n"), HookState::Missing);
        assert_eq!(
            parse_status("partially installed: Stop, Notification\n"),
            HookState::Partial
        );
        // With the events the installed CLI needs and lacks (#984): Repair.
        assert_eq!(
            parse_status("partially installed: Stop; missing: PermissionRequest\nmcp: installed\n"),
            HookState::Partial
        );
        assert_eq!(parse_status(""), HookState::Unknown);
        assert_eq!(parse_status("whatever"), HookState::Unknown);
    }

    #[test]
    fn the_mcp_line_follows_the_hooks_line() {
        let out = "installed\nmcp: not installed\n";
        assert_eq!(parse_status(out), HookState::Installed);
        assert_eq!(parse_mcp(out), Some(HookState::Missing));
        assert_eq!(
            parse_mcp("not installed\nmcp: installed"),
            Some(HookState::Installed)
        );
        assert_eq!(parse_mcp("installed\nmcp: unavailable"), None);
        assert_eq!(parse_mcp("installed\n"), None);
        assert_eq!(parse_mcp("installed\nmcp: ?"), Some(HookState::Unknown));
    }

    #[test]
    fn status_carries_the_mcp_state_of_each_agent() {
        let all = status_all(&fake(Ok("installed\nmcp: not installed\n")), &[]);
        assert!(all.iter().all(|s| s.mcp == Some(HookState::Missing)));
        assert!(all.iter().all(|s| s.state == HookState::Installed));
    }

    #[test]
    fn status_asks_for_every_agent() {
        let exec = fake(Ok("not installed\n"));
        let all = status_all(&exec, &[]);
        assert_eq!(
            all,
            vec![
                HookStatus {
                    agent: "claude".into(),
                    state: HookState::Missing,
                    mcp: None,
                    account: None
                },
                HookStatus {
                    agent: "copilot".into(),
                    state: HookState::Missing,
                    mcp: None,
                    account: None
                },
                HookStatus {
                    agent: "gemini".into(),
                    state: HookState::Missing,
                    mcp: None,
                    account: None
                },
                HookStatus {
                    agent: "codex".into(),
                    state: HookState::Missing,
                    mcp: None,
                    account: None
                },
                HookStatus {
                    agent: "opencode".into(),
                    state: HookState::Missing,
                    mcp: None,
                    account: None
                },
            ]
        );
        assert_eq!(
            *exec.calls.borrow(),
            [
                "integration status claude",
                "integration status copilot",
                "integration status gemini",
                "integration status codex",
                "integration status opencode"
            ]
        );
    }

    #[test]
    fn a_failing_cli_is_unknown_not_missing() {
        let all = status_all(&fake(Err("not found")), &[]);
        assert!(all.iter().all(|s| s.state == HookState::Unknown));
    }

    #[test]
    fn install_runs_the_cli_for_a_known_agent() {
        let exec = fake(Ok("installed in x\n"));
        assert_eq!(install(&exec, "copilot"), Ok(()));
        assert_eq!(*exec.calls.borrow(), ["integration install copilot"]);
    }

    #[test]
    fn install_refuses_an_unknown_agent_and_passes_errors_on() {
        let exec = fake(Ok(""));
        assert!(install(&exec, "../x").is_err());
        assert!(exec.calls.borrow().is_empty());
        assert_eq!(install(&fake(Err("boom")), "claude"), Err("boom".into()));
    }

    #[test]
    fn an_account_row_follows_the_defaults_and_its_hooks_go_to_its_directory() {
        let dir = Path::new("/home/u/.claude-work");
        let file = dir.join("settings.json").to_string_lossy().into_owned();
        let accounts = [
            AccountDir {
                agent: "claude".into(),
                name: "work".into(),
                dir: dir.into(),
            },
            AccountDir {
                agent: "copilot".into(),
                name: "x".into(),
                dir: "/c".into(),
            },
        ];
        let exec = fake(Ok("installed\nmcp: installed\n"));
        let all = status_all(&exec, &accounts);
        assert_eq!(
            all.len(),
            AGENTS.len() + 1,
            "no row for an agent without account hooks"
        );
        let row = all.last().unwrap();
        assert_eq!(row.agent, "claude");
        assert_eq!(row.account.as_deref(), Some("work"));
        assert_eq!(row.state, HookState::Installed);
        assert_eq!(row.mcp, None, "the MCP entry of an account is not managed");
        assert_eq!(
            exec.calls.borrow().last().unwrap(),
            &format!("integration status claude --settings {file}")
        );

        let exec = fake(Ok(""));
        install_account(&exec, &accounts[0]).unwrap();
        uninstall_account(&exec, &accounts[0]).unwrap();
        install_account(&exec, &accounts[1]).unwrap();
        assert_eq!(
            *exec.calls.borrow(),
            [
                format!("integration install claude --settings {file}"),
                format!("integration uninstall claude --settings {file}")
            ]
        );
        assert_eq!(
            install_account(&fake(Err("boom")), &accounts[0]),
            Err("boom".into())
        );
    }

    #[test]
    fn account_rows_serialize_the_account_and_default_rows_do_not() {
        let row = |account: Option<&str>| HookStatus {
            agent: "claude".into(),
            state: HookState::Missing,
            mcp: None,
            account: account.map(str::to_owned),
        };
        assert_eq!(
            serde_json::to_value(row(Some("work"))).unwrap(),
            serde_json::json!({"agent": "claude", "state": "missing", "mcp": null, "account": "work"})
        );
        assert!(
            serde_json::to_value(row(None))
                .unwrap()
                .get("account")
                .is_none()
        );
    }

    #[cfg(unix)]
    #[test]
    fn status_does_not_stage_and_install_does() {
        use std::cell::Cell;
        let program = Path::new("/mnt/app/poimen-server");
        let staged = || poimen_server::Staged {
            program: "/data/bin/1/poimen-server".into(),
            hook_exe: Some("/data/bin/current".into()),
        };

        let calls = Cell::new(0);
        let prepare = |_: &Path| {
            calls.set(calls.get() + 1);
            Some(staged())
        };
        assert_eq!(
            staged_for(&["integration", "status", "claude"], program, prepare),
            None
        );
        assert_eq!(calls.get(), 0);

        assert_eq!(
            staged_for(&["integration", "install", "claude"], program, prepare),
            Some(staged())
        );
        assert_eq!(calls.get(), 1);
    }
}
