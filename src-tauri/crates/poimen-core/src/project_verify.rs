//! The `verify` keys of the project file (`verify`, `verifyPolicy`, `verifyTimeoutMinutes`),
//! whether the command may run, where and with which argv. Nothing here runs it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::project::{self, command_for};
use crate::sandbox_roots::{Records, could_write};
use crate::trust::{Gate, Sources, gate};
use crate::worktree::{main_worktree_with, toplevel_with};

/// Time limit of a verify without `verifyTimeoutMinutes`.
const DEFAULT_TIMEOUT_MINUTES: u32 = 10;
/// Largest `verifyTimeoutMinutes`.
const MAX_TIMEOUT_MINUTES: u32 = 120;

/// What a failed verify does (`verifyPolicy`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum VerifyPolicy {
    /// The result is reported (the default).
    #[default]
    Report,
    /// The work goes back to the agent.
    Return,
}

/// The verify of a project file for one platform.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct VerifyCommand {
    pub command: String,
    pub policy: VerifyPolicy,
    pub timeout_minutes: u32,
}

/// Reads the verify keys of the project file `data` for `platform`; `None` without a `verify`
/// for it, and then the two other keys are not looked at.
pub(crate) fn parse(
    file: &str,
    data: &Value,
    platform: &str,
    warnings: &mut Vec<String>,
) -> Option<VerifyCommand> {
    if data["verify"].is_null() {
        return None;
    }
    let mut warn = |key: &str, msg: &str| warnings.push(format!("{file}: {key}: {msg}"));
    let command = match command_for(&data["verify"], platform) {
        Ok(Some(command)) => command,
        Ok(None) => {
            warn("verify", &format!("no command for {platform}; skipped"));
            return None;
        }
        Err(e) => {
            warn("verify", &e);
            return None;
        }
    };
    let policy = match &data["verifyPolicy"] {
        Value::Null => VerifyPolicy::Report,
        value => match value.as_str() {
            Some("report") => VerifyPolicy::Report,
            Some("return") => VerifyPolicy::Return,
            _ => {
                let msg = "expected \"report\" or \"return\"; using \"report\"";
                warn("verifyPolicy", msg);
                VerifyPolicy::Report
            }
        },
    };
    let timeout_minutes = match &data["verifyTimeoutMinutes"] {
        Value::Null => DEFAULT_TIMEOUT_MINUTES,
        // `30.0` is a whole number too, as for `"type": "integer"` of the schema.
        value => match value
            .as_f64()
            .filter(|n| n.fract() == 0.0 && (1.0..=f64::from(MAX_TIMEOUT_MINUTES)).contains(n))
        {
            Some(n) => n as u32,
            None => {
                let msg = "expected a whole number from 1 to 120; using 10";
                warn("verifyTimeoutMinutes", msg);
                DEFAULT_TIMEOUT_MINUTES
            }
        },
    };
    Some(VerifyCommand {
        command,
        policy,
        timeout_minutes,
    })
}

/// Whether and how the verify of a repository may run.
#[derive(Debug, Clone, PartialEq)]
pub enum VerifyPlan {
    /// The project file has no verify for this platform.
    None,
    /// It has one, but the project file is not trusted: nothing runs.
    Untrusted,
    Run(VerifyCommand),
}

/// Decides through `trust::gate` (never asks here: no answer is passed) and reads the command
/// from the same `sources`.
pub fn verify_plan(sources: &Sources, trusted: &BTreeMap<String, String>) -> VerifyPlan {
    let verify = sources.project.as_ref().and_then(|(path, text)| {
        project::parse(path, text, project::platform())
            .config
            .verify
    });
    let Some(verify) = verify else {
        return VerifyPlan::None;
    };
    match gate(sources, trusted, None) {
        Gate::Run { .. } => VerifyPlan::Run(verify),
        _ => VerifyPlan::Untrusted,
    }
}

/// What a verify for the worktree of a directory does.
#[derive(Debug, Clone, PartialEq)]
pub enum VerifyRun {
    /// The project has no verify for this platform.
    None,
    /// The project file is not trusted.
    Untrusted,
    /// A sandboxed process could write the worktree: the trust is in the command, not in the
    /// files it starts.
    Sandboxed,
    /// Run `command` in `dir`.
    Run {
        command: VerifyCommand,
        dir: PathBuf,
    },
}

/// Decides for the worktree `cwd` is in: its top level (else `cwd`) is where the command runs,
/// and the project file and trust of the main checkout (else of that directory) count, so a
/// worker cannot change its own check. `records` say what a sandboxed process could write.
pub fn verify_run(records: &Records, home: &Path, cwd: &Path) -> VerifyRun {
    let dir = toplevel_with(records, cwd).unwrap_or_else(|_| cwd.to_path_buf());
    let root = main_worktree_with(records, cwd).unwrap_or_else(|_| dir.clone());
    let sources = Sources::read(&root.to_string_lossy());
    match verify_plan(&sources, &crate::settings::trusted_projects(home)) {
        VerifyPlan::None => VerifyRun::None,
        VerifyPlan::Untrusted => VerifyRun::Untrusted,
        VerifyPlan::Run(_) if could_write(records, &dir) => VerifyRun::Sandboxed,
        VerifyPlan::Run(command) => VerifyRun::Run { command, dir },
    }
}

/// The verify command through the user's shell, as the teardown runs.
pub fn verify_argv(command: &str) -> Vec<String> {
    project::shell_argv(
        project::platform(),
        std::env::var("SHELL").ok().as_deref(),
        project::has_pwsh(),
        command,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trust::sha256_hex;

    fn sources(text: &str) -> Sources {
        Sources {
            root: "/r".into(),
            project: Some(("/r/.poimen/config.json".into(), text.into())),
            legacy: None,
            include: None,
        }
    }

    #[test]
    fn verify_plan_follows_the_trust_gate() {
        let text = r#"{"verify": "make check", "verifyPolicy": "return"}"#;
        let none = BTreeMap::new();
        let trusted = BTreeMap::from([("/r".to_owned(), sha256_hex(text))]);
        let stale = BTreeMap::from([("/r".to_owned(), sha256_hex("{}"))]);
        assert_eq!(verify_plan(&sources(text), &none), VerifyPlan::Untrusted);
        assert_eq!(verify_plan(&sources(text), &stale), VerifyPlan::Untrusted);
        assert_eq!(
            verify_plan(&sources(text), &trusted),
            VerifyPlan::Run(VerifyCommand {
                command: "make check".into(),
                policy: VerifyPolicy::Return,
                timeout_minutes: 10,
            })
        );
    }

    #[test]
    fn verify_plan_is_none_without_a_verify() {
        let none = BTreeMap::new();
        let without = sources(r#"{"setup": "make"}"#);
        assert_eq!(verify_plan(&without, &none), VerifyPlan::None);
        assert_eq!(verify_plan(&Sources::default(), &none), VerifyPlan::None);
    }

    /// Native Windows has no sandbox, so no such record.
    #[cfg(unix)]
    #[test]
    fn a_verify_runs_only_where_no_sandbox_could_write() {
        use crate::sandbox_roots::{NONE, Roots};
        let dir = crate::test_dir::TestDir::new("poimen-project-verify-");
        let root = dir.canonicalize().unwrap();
        let (home, repo) = (root.join("home"), root.join("repo"));
        std::fs::create_dir_all(repo.join(".poimen")).unwrap();
        crate::worktree::git(&root, &["init", "-q", "repo"]).unwrap();
        // The key of the trust is the path git prints.
        let key = main_worktree_with(&NONE, &repo).unwrap();
        let text = r#"{"verify": "make check"}"#;
        std::fs::write(repo.join(".poimen/config.json"), text).unwrap();
        let config = crate::settings::config_path(&home);
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        let hash = sha256_hex(text);
        let trusted = serde_json::json!({ "trustedProjects": { key.to_str().unwrap(): hash } });
        std::fs::write(config, trusted.to_string()).unwrap();

        let written = Ok(Roots {
            common: vec![repo.join(".git")],
            write: vec![repo.clone()],
        });
        assert_eq!(verify_run(&written, &home, &repo), VerifyRun::Sandboxed);
        let run = verify_run(&NONE, &home, &repo);
        assert!(matches!(run, VerifyRun::Run { .. }), "{run:?}");
        // Without git the directory itself counts: it is the root of the trusted project.
        let unreadable = Err("the records cannot be read".to_owned());
        let run = verify_run(&unreadable, &home, &repo);
        assert!(!matches!(run, VerifyRun::Run { .. }), "{run:?}");
    }
}
