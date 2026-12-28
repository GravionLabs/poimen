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
use poimen_core::sandbox_roots::{self, Records};
use poimen_core::schedules::{Schedules, is_workflow};
use poimen_protocol::TerminalStatus;

use super::configured;
use super::script_runs::ScriptDue;
use crate::sandbox::{
    self, DenialFeed, DenialSpec, Profile, SandboxEngine, SandboxStart, SrtEngine, Wrapped,
};
use crate::store;
use crate::{Inner, Server, Shared, lock};

#[derive(Default)]
pub(super) struct Sandboxes {
    /// Replaces `srt` in tests ([`Server::set_sandbox_engine`]).
    engine: Option<Arc<dyn SandboxEngine>>,
    /// The files to remove once the terminal of a run ended, by terminal id.
    files: HashMap<String, Vec<PathBuf>>,
    /// The refused hosts of a sandboxed process, by terminal id.
    feeds: HashMap<String, DenialFeed>,
    /// Where what brings a feed back after a restart lies.
    dir: PathBuf,
}

impl fmt::Debug for Sandboxes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sandboxes")
            .field("files", &self.files)
            .field("feeds", &self.feeds.keys())
            .finish_non_exhaustive()
    }
}

impl Sandboxes {
    /// Keeps what the start of `terminal_id` needs while it runs; `dir` gets what brings the
    /// reading of its denials back after a server restart.
    pub(super) fn keep(&mut self, terminal_id: &str, wrapped: Option<Wrapped>, dir: &Path) {
        let Some(wrapped) = wrapped else {
            return;
        };
        if !wrapped.files.is_empty() {
            self.files.insert(terminal_id.to_owned(), wrapped.files);
        }
        if let Some(spec) = wrapped.denials {
            dir.clone_into(&mut self.dir);
            persist(dir, terminal_id, &spec);
            let mut feed = DenialFeed::new(spec, terminal_id);
            feed.removed(&wrapped.removed);
            self.feeds.insert(terminal_id.to_owned(), feed);
        }
    }

    pub(super) fn ended(&mut self, terminal_id: &str) {
        for file in self.files.remove(terminal_id).into_iter().flatten() {
            let _ = std::fs::remove_file(file);
        }
        if let Some(feed) = self.feeds.remove(terminal_id) {
            feed.finish();
            let _ = std::fs::remove_file(state_file(&self.dir, terminal_id));
        }
    }

    /// Turns the denials the engines wrote since the last turn into events.
    fn follow(&mut self) {
        for (terminal_id, feed) in &mut self.feeds {
            if feed.poll() {
                persist(&self.dir, terminal_id, &feed.spec);
            }
        }
    }

    /// Reads on for the sandboxed terminals that outlived the server; the files of the others
    /// are removed.
    fn restore(&mut self, dir: &Path, running: &[&str]) {
        dir.clone_into(&mut self.dir);
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let Some(id) = name
                .to_str()
                .and_then(|n| n.strip_prefix("denials-")?.strip_suffix(".json"))
            else {
                continue;
            };
            let spec = std::fs::read(entry.path()).ok();
            let spec = spec.and_then(|text| serde_json::from_slice::<DenialSpec>(&text).ok());
            match spec {
                Some(spec) if running.contains(&id) => {
                    let feed = DenialFeed::new(spec, id);
                    self.feeds.insert(id.to_owned(), feed);
                }
                spec => {
                    let _ = spec.map(|s| std::fs::remove_file(s.file));
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
}

fn state_file(dir: &Path, terminal_id: &str) -> PathBuf {
    dir.join(format!("denials-{terminal_id}.json"))
}

fn persist(dir: &Path, terminal_id: &str, spec: &DenialSpec) {
    let written = crate::sealed::writing(dir).and_then(|_writing| {
        std::fs::create_dir_all(dir)?;
        let text = serde_json::to_vec(spec)?;
        store::write_private(&state_file(dir, terminal_id), &text)
    });
    if let Err(e) = written {
        eprintln!("poimen-server: a restart loses the refused hosts of {terminal_id}: {e}");
    }
}

/// A run the server starts itself.
pub(super) struct Run<'a> {
    pub(super) cwd: &'a str,
    pub(super) harness: &'a str,
    /// What the log names.
    pub(super) label: &'a str,
    /// What the run of the refused hosts is called.
    pub(super) title: &'a str,
    pub(super) hosts: &'a [String],
    pub(super) secrets: &'a [sandbox_profile::Secret],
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
    let declared = declared.map(|v| serde_json::to_value(v).unwrap_or_default());
    sandbox_profile::of_script(default, declared.as_ref(), in_repository)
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
        self: &Arc<Self>,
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
            title: &due.name,
            hosts: &settings.hosts,
            secrets: &settings.secrets,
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
        self: &Arc<Self>,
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
        let denials = self.sandbox_dir().join(format!("{id}.denials"));
        let root = sandbox::root_of(Path::new(run.cwd));
        let access = match self.open_access(profile, run.harness, &root) {
            Ok(access) => access,
            Err(e) => return self.refused(profile, &format!("no socket: {e}"), run),
        };
        let start = SandboxStart {
            profile,
            root: Some(&root),
            id: &id,
            argv: command,
            cwd: Path::new(run.cwd),
            env: &env,
            harness: run.harness,
            socket: Some(&sandbox::socket_of(&self.socket, &access.key)),
            server_dir: self.socket.parent(),
            events_dir: events_dir.as_deref(),
            write: locks.as_slice(),
            hosts: run.hosts,
            secrets: run.secrets,
            denials: Some(&denials),
        };
        let engine = lock(&self.inner).schedules.sandboxes.engine.clone();
        let engine = engine
            .unwrap_or_else(|| Arc::new(SrtEngine::system(self.home.clone(), self.sandbox_dir())));
        let mut wrapped = match sandbox::wrap(engine.as_ref(), &start) {
            Ok(wrapped) => wrapped,
            Err(reason) => {
                self.close_access(Some(&access));
                return self.refused(profile, &reason, run);
            }
        };
        wrapped.access = Some(access);
        wrapped.denials = Some(DenialSpec {
            profile: profile.name().to_owned(),
            cwd: PathBuf::from(run.cwd),
            title: run.title.to_owned(),
            events_dir: events_dir.clone(),
            file: denials,
            read: 0,
            added: std::mem::take(&mut wrapped.added),
        });
        wrapped.files.extend(run.event.map(Path::to_owned));
        wrapped
    }
}

impl Shared {
    /// Where the files of sandboxed starts go; no sandboxed process writes there.
    pub(crate) fn sandbox_dir(&self) -> PathBuf {
        self.state_file.with_file_name("sandbox")
    }

    /// What the sandboxed processes of this server could write, as recorded now. Read again
    /// before each step that takes long: a sandbox may have started meanwhile.
    pub(crate) fn sandbox_records(&self) -> Records {
        sandbox_roots::load_from(&self.sandbox_dir())
    }

    /// The run `wrapped` was made for did not start.
    pub(super) fn drop_wrapped(&self, wrapped: Option<&Wrapped>) {
        let Some(wrapped) = wrapped else { return };
        self.close_access(wrapped.access.as_ref());
        for file in &wrapped.files {
            let _ = std::fs::remove_file(file);
        }
    }

    /// After a restart: reads the denials of the sandboxed terminals that still run.
    pub(crate) fn restore_sandboxes(&self, inner: &mut Inner) {
        let running: Vec<&str> = (inner.terminals.iter())
            .filter(|t| t.sandboxed && t.info.status == TerminalStatus::Running)
            .map(|t| t.info.id.as_str())
            .collect();
        let dir = self.sandbox_dir();
        inner.schedules.sandboxes.restore(&dir, &running);
        match sandbox_roots::remove_added(&dir) {
            Ok(files) => {
                for file in files {
                    self.log("sandbox", &sandbox::removed_text(&file));
                }
            }
            Err(e) => self.log("sandbox", &format!("the records cannot be read: {e}")),
        }
    }

    /// One turn of reading the denials of the sandboxed processes.
    pub(crate) fn follow_sandboxes(&self) {
        lock(&self.inner).schedules.sandboxes.follow();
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
    fn a_running_sandbox_is_read_on_after_a_restart_and_an_ended_one_is_forgotten() {
        let dir = crate::test_dir::TestDir::new("sandbox-restore");
        let spec = |name: &str| DenialSpec {
            profile: "worktree".into(),
            cwd: dir.to_path_buf(),
            title: name.into(),
            events_dir: None,
            file: dir.join(name),
            read: 7,
            added: Vec::new(),
        };
        for id in ["t1", "t2"] {
            std::fs::write(dir.join(id), "").unwrap();
            persist(&dir, id, &spec(id));
        }
        let mut sandboxes = Sandboxes::default();
        sandboxes.restore(&dir, &["t1"]);
        assert_eq!(sandboxes.feeds["t1"].spec, spec("t1"));
        assert!(!state_file(&dir, "t2").exists());
        assert!(!dir.join("t2").exists());
        sandboxes.ended("t1");
        assert!(!state_file(&dir, "t1").exists());
        assert!(!dir.join("t1").exists());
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
