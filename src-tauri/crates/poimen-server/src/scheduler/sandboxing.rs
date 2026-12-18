//! The sandbox of the runs the server starts on its own (ADR 0044): a triggered gh-aw run gets
//! the profile of `triggers.workflowSandbox`, `worktree` without an entry;
//! an agent script and a scheduled command of a task mode get theirs from the settings, the
//! script or the mode.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use poimen_core::agent_events::shared_dir_here;
use poimen_core::sandbox_profile;
use poimen_core::schedules::{Schedules, is_workflow};

use super::configured;
use super::script_runs::ScriptDue;
use crate::sandbox::{self, Profile, SandboxEngine, SandboxStart, SrtEngine, Wrapped};
use crate::{Server, Shared, lock};

#[derive(Default)]
pub(super) struct Sandboxes {
    /// Replaces `srt` in tests ([`Server::set_sandbox_engine`]).
    engine: Option<Arc<dyn SandboxEngine>>,
    /// The files to remove once the terminal of a run ended, by terminal id.
    files: HashMap<String, Vec<PathBuf>>,
}

impl fmt::Debug for Sandboxes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sandboxes")
            .field("files", &self.files)
            .finish_non_exhaustive()
    }
}

impl Sandboxes {
    pub(super) fn keep(&mut self, terminal_id: &str, files: Vec<PathBuf>) {
        if !files.is_empty() {
            self.files.insert(terminal_id.to_owned(), files);
        }
    }

    pub(super) fn ended(&mut self, terminal_id: &str) {
        for file in self.files.remove(terminal_id).into_iter().flatten() {
            let _ = std::fs::remove_file(file);
        }
    }
}

/// A run the server starts itself.
pub(super) struct Run<'a> {
    pub(super) cwd: &'a str,
    pub(super) harness: &'a str,
    /// What the log names.
    pub(super) label: &'a str,
    pub(super) hosts: &'a [String],
    /// The event file of a triggered run.
    pub(super) event: Option<&'a Path>,
}

/// The profile of the agent script at `path` of `root`: the frontmatter's `sandbox` over the
/// settings' default (a repository's script only tightens). An unreadable script gives the
/// default: the runner refuses it.
fn script_profile(default: Profile, root: &str, path: &str) -> Result<Profile, String> {
    let file = Path::new(root).join(path);
    let script = std::fs::read(&file)
        .ok()
        .and_then(|bytes| agent_scripts::dir::load_bytes(&file, bytes).ok()?.ok());
    let declared = script.as_ref().and_then(|s| s.extra.get("sandbox"));
    let in_repository = Path::new(path).is_relative();
    match declared {
        None => Ok(default),
        Some(value) => {
            sandbox_profile::of_script(default, value.as_str().or(Some("")), in_repository)
        }
    }
}

/// The profile of the workflow; `config` is `None` when it cannot be read.
fn profile_of(config: Option<Schedules>, root: &str, path: &str) -> Profile {
    let config = config.unwrap_or_default();
    // The config reader left an unknown name out, so the default is the fallback.
    Profile::parse(config.sandbox(root, path)).unwrap_or(Profile::Worktree)
}

impl Shared {
    /// What the run `due` starts instead of `command`; `None` when it is not sandboxed. `event`
    /// is the run's event file, which the sandboxed process cannot remove itself. A profile that
    /// is not available gives a command that says why: the agent does not start.
    pub(super) fn sandboxed(
        &self,
        due: &ScriptDue,
        command: &[String],
        search_path: &str,
        event: Option<&Path>,
    ) -> Option<Wrapped> {
        let settings = sandbox_profile::settings_of_home(self.home.as_deref());
        let profile = if is_workflow(&due.path) {
            let config = configured(self.home.as_deref());
            Ok(profile_of(config, &due.root, &due.path))
        } else {
            script_profile(settings.profile, &due.root, &due.path)
        };
        let harness = match due.harness.as_str() {
            "" => "claude",
            harness => harness,
        };
        let run = Run {
            cwd: &due.root,
            harness,
            label: &due.path,
            hosts: &settings.hosts,
            event,
        };
        match profile {
            Ok(Profile::None) => None,
            Ok(profile) => Some(self.wrap_run(profile, command, search_path, &run)),
            Err(reason) => Some(self.refused(Profile::Offline, &reason, &run)),
        }
    }

    fn refused(&self, profile: Profile, reason: &str, run: &Run<'_>) -> Wrapped {
        self.log("server", &format!("{} not started: {reason}", run.label));
        if let Some(file) = run.event {
            let _ = std::fs::remove_file(file);
        }
        Wrapped {
            argv: sandbox::refusal(std::env::consts::OS, profile, reason),
            ..Wrapped::default()
        }
    }

    /// `command` wrapped for `profile`; where the profile is not available, a command that says
    /// why.
    pub(super) fn wrap_run(
        &self,
        profile: Profile,
        command: &[String],
        search_path: &str,
        run: &Run<'_>,
    ) -> Wrapped {
        let events_dir = lock(&self.events_dir).clone().or_else(shared_dir_here);
        // The run lock of `agent-scripts`.
        let locks = agent_scripts::dir::state_dir().map(|dir| dir.join("locks"));
        let env = BTreeMap::from([("PATH".to_owned(), search_path.to_owned())]);
        let id = self.new_id("sandbox");
        let start = SandboxStart {
            profile,
            id: &id,
            argv: command,
            cwd: Path::new(run.cwd),
            env: &env,
            harness: run.harness,
            socket: &self.socket,
            events_dir: events_dir.as_deref(),
            write: locks.as_slice(),
            hosts: run.hosts,
        };
        let engine = lock(&self.inner).schedules.sandboxes.engine.clone();
        let engine = engine.unwrap_or_else(|| {
            let settings = self.state_file.with_file_name("sandbox");
            Arc::new(SrtEngine::system(self.home.clone(), settings))
        });
        let mut wrapped = match sandbox::wrap(engine.as_ref(), &start) {
            Ok(wrapped) => wrapped,
            Err(reason) => return self.refused(profile, &reason, run),
        };
        wrapped.files.extend(run.event.map(Path::to_owned));
        wrapped
    }
}

impl Server {
    /// Replaces the sandbox engine; tests give one that needs no `srt`.
    #[doc(hidden)]
    pub fn set_sandbox_engine(&self, engine: Arc<dyn SandboxEngine>) {
        lock(&self.shared.inner).schedules.sandboxes.engine = Some(engine);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_config_that_cannot_be_read_still_gives_worktree() {
        let workflow = ".github/workflows/a.md";
        assert_eq!(profile_of(None, "/r", workflow), Profile::Worktree);
    }

    #[test]
    fn a_triggered_script_of_a_repository_never_loosens_the_default() {
        let dir = tempfile::tempdir().expect("a directory");
        let root = dir.path().to_str().expect("utf-8");
        let write = |sandbox: &str| {
            let text = format!("---\nname: a\n{sandbox}---\nLook.\n");
            std::fs::write(dir.path().join("a.md"), text).expect("written");
        };
        for (frontmatter, default, want) in [
            ("", Profile::None, Profile::None),
            ("", Profile::Worktree, Profile::Worktree),
            ("sandbox: offline\n", Profile::None, Profile::Offline),
            ("sandbox: none\n", Profile::Worktree, Profile::Worktree),
        ] {
            write(frontmatter);
            assert_eq!(
                script_profile(default, root, "a.md"),
                Ok(want),
                "{frontmatter}"
            );
        }
        write("sandbox: [1]\n");
        assert!(script_profile(Profile::None, root, "a.md").is_err());
    }
}
