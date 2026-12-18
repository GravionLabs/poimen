//! The sandbox of the runs the server starts on its own (ADR 0044): a triggered gh-aw run gets
//! the profile of `triggers.workflowSandbox`, `worktree` without an entry.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use poimen_core::agent_events::shared_dir_here;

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
        if !due.path.starts_with(".github/workflows/") {
            return None;
        }
        let config = configured(self.home.as_deref()).unwrap_or_default();
        let name = config.sandbox(&due.root, &due.path);
        // The config reader left an unknown name out, so the default is the fallback.
        let profile = Profile::parse(name).unwrap_or(Profile::Worktree);
        if profile == Profile::None {
            return None;
        }
        let events_dir = lock(&self.events_dir).clone().or_else(shared_dir_here);
        // The run lock of `agent-scripts`.
        let locks = agent_scripts::dir::state_dir().map(|dir| dir.join("locks"));
        let env = BTreeMap::from([("PATH".to_owned(), search_path.to_owned())]);
        let id = self.new_id("sandbox");
        let start = SandboxStart {
            profile,
            id: &id,
            argv: command,
            cwd: Path::new(&due.root),
            env: &env,
            harness: match due.harness.as_str() {
                "" => "claude",
                harness => harness,
            },
            socket: &self.socket,
            events_dir: events_dir.as_deref(),
            write: locks.as_slice(),
        };
        let engine = lock(&self.inner).schedules.sandboxes.engine.clone();
        let engine = engine.unwrap_or_else(|| {
            let settings = self.state_file.with_file_name("sandbox");
            Arc::new(SrtEngine::system(self.home.clone(), settings))
        });
        let mut wrapped = match sandbox::wrap(engine.as_ref(), &start) {
            Ok(wrapped) => wrapped,
            Err(reason) => {
                self.log("server", &format!("{} not started: {reason}", due.path));
                if let Some(file) = event {
                    let _ = std::fs::remove_file(file);
                }
                return Some(Wrapped {
                    argv: sandbox::refusal(std::env::consts::OS, profile, &reason),
                    ..Wrapped::default()
                });
            }
        };
        wrapped.files.extend(event.map(Path::to_owned));
        Some(wrapped)
    }
}

impl Server {
    /// Replaces the sandbox engine; tests give one that needs no `srt`.
    #[doc(hidden)]
    pub fn set_sandbox_engine(&self, engine: Arc<dyn SandboxEngine>) {
        lock(&self.shared.inner).schedules.sandboxes.engine = Some(engine);
    }
}
