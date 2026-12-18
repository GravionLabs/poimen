//! The sandbox of the runs the server starts on its own (ADR 0044): a triggered gh-aw run gets
//! the profile of `triggers.workflowSandbox`, `worktree` without an entry.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use poimen_core::agent_events::shared_dir_here;
use poimen_core::schedules::{Schedules, is_workflow};
use poimen_protocol::TerminalStatus;

use super::configured;
use super::script_runs::ScriptDue;
use crate::sandbox::{
    self, Network, NetworkSpec, Profile, SandboxEngine, SandboxStart, SrtEngine, Wrapped,
};
use crate::{Inner, Server, Shared, lock};

#[derive(Default)]
pub(super) struct Sandboxes {
    /// Replaces `srt` in tests ([`Server::set_sandbox_engine`]).
    engine: Option<Arc<dyn SandboxEngine>>,
    /// The files to remove once the terminal of a run ended, by terminal id.
    files: HashMap<String, Vec<PathBuf>>,
    /// The proxy of a sandboxed process, by terminal id.
    networks: HashMap<String, Arc<Network>>,
}

impl fmt::Debug for Sandboxes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sandboxes")
            .field("files", &self.files)
            .field("networks", &self.networks)
            .finish_non_exhaustive()
    }
}

impl Sandboxes {
    /// Keeps what the start of `terminal_id` needs while it runs; `dir` gets what brings its
    /// proxy back after a server restart.
    pub(super) fn keep(&mut self, terminal_id: &str, wrapped: Option<Wrapped>, dir: &Path) {
        let Some(wrapped) = wrapped else {
            return;
        };
        if !wrapped.files.is_empty() {
            self.files.insert(terminal_id.to_owned(), wrapped.files);
        }
        if let Some(network) = wrapped.network {
            if let Err(e) = network.persist(dir, terminal_id) {
                eprintln!("poimen-server: a restart loses the sandbox proxy: {e}");
            }
            self.networks.insert(terminal_id.to_owned(), network);
        }
    }

    pub(super) fn ended(&mut self, terminal_id: &str) {
        for file in self.files.remove(terminal_id).into_iter().flatten() {
            let _ = std::fs::remove_file(file);
        }
        if let Some(network) = self.networks.remove(terminal_id) {
            network.ended();
        }
    }

    /// Starts the proxies of the sandboxed terminals that outlived the server, on their ports;
    /// the files of the others are removed. Returns why one could not start.
    fn restore(&mut self, dir: &Path, running: &[&str]) -> Vec<String> {
        let mut failed = Vec::new();
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let Some(id) = name
                .to_str()
                .and_then(|n| n.strip_prefix("net-")?.strip_suffix(".json"))
            else {
                continue;
            };
            let spec = running
                .contains(&id)
                .then(|| std::fs::read(entry.path()).ok());
            let spec = spec
                .flatten()
                .and_then(|text| serde_json::from_slice::<NetworkSpec>(&text).ok());
            let Some(spec) = spec else {
                let _ = std::fs::remove_file(entry.path());
                continue;
            };
            match Network::start(spec) {
                Ok(network) => {
                    network.owns(entry.path(), id);
                    self.networks.insert(id.to_owned(), Arc::new(network));
                }
                Err(e) => failed.push(format!("{id} has no network: {e}")),
            }
        }
        failed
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
        if !is_workflow(&due.path) {
            return None;
        }
        let config = configured(self.home.as_deref());
        let profile = profile_of(config, &due.root, &due.path);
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
            proxy: None,
        };
        let spec = NetworkSpec {
            profile: profile.name().to_owned(),
            allowed: sandbox::domains(&start),
            user_hosts: profile == Profile::Worktree,
            cwd: PathBuf::from(&due.root),
            title: due.name.clone(),
            home: self.home.clone(),
            events_dir: events_dir.clone(),
            port: 0,
        };
        let engine = lock(&self.inner).schedules.sandboxes.engine.clone();
        let engine = engine
            .unwrap_or_else(|| Arc::new(SrtEngine::system(self.home.clone(), self.sandbox_dir())));
        let proxied = Network::start(spec)
            .map_err(|e| format!("the sandbox proxy cannot start: {e}"))
            .and_then(|network| {
                let start = SandboxStart {
                    proxy: Some(network.port()),
                    ..start
                };
                let mut wrapped = sandbox::wrap(engine.as_ref(), &start)?;
                wrapped.network = Some(Arc::new(network));
                Ok(wrapped)
            });
        let mut wrapped = match proxied {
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

impl Shared {
    /// Where the files of sandboxed starts go; no sandboxed process writes there.
    pub(super) fn sandbox_dir(&self) -> PathBuf {
        self.state_file.with_file_name("sandbox")
    }

    /// After a restart: the proxies of the sandboxed terminals that are still running.
    pub(crate) fn restore_sandboxes(&self, inner: &mut Inner) {
        let running: Vec<&str> = (inner.terminals.iter())
            .filter(|t| t.sandboxed && t.info.status == TerminalStatus::Running)
            .map(|t| t.info.id.as_str())
            .collect();
        let dir = self.sandbox_dir();
        for failed in inner.schedules.sandboxes.restore(&dir, &running) {
            self.log("server", &failed);
        }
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
    fn a_running_sandbox_gets_its_port_back_after_a_restart_and_an_ended_one_is_forgotten() {
        let dir = crate::test_dir::TestDir::new("sandbox-restore");
        let spec = |title: &str| NetworkSpec {
            profile: "worktree".into(),
            allowed: Vec::new(),
            user_hosts: true,
            cwd: dir.to_path_buf(),
            title: title.into(),
            home: None,
            events_dir: None,
            port: 0,
        };
        let running = Network::start(spec("a")).unwrap();
        running.persist(&dir, "t1").unwrap();
        let port = running.port();
        // The server stops: the proxy goes, its file stays.
        drop(running);
        let gone = Network::start(spec("b")).unwrap();
        gone.persist(&dir, "t2").unwrap();

        let mut sandboxes = Sandboxes::default();
        // The old accept loop may still hold the port for a moment.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !sandboxes.restore(&dir, &["t1"]).is_empty() {
            assert!(std::time::Instant::now() < deadline, "the port stays taken");
            std::thread::yield_now();
            gone.persist(&dir, "t2").unwrap();
        }
        assert_eq!(sandboxes.networks["t1"].port(), port);
        assert!(!dir.join("net-t2.json").exists());
    }
}
