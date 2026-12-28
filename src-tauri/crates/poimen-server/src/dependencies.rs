//! What the server asks its outside with: the clock, the command line tools and the limits of its
//! waits. The defaults are the real ones; a test passes others to [`Server::bind_with`]. The server
//! takes them over when it is created and never replaces one, so they need no lock.
//!
//! [`Server::bind_with`]: crate::Server::bind_with

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use poimen_core::{agent_events, azure_devops, github, keep_awake, repo_list, repos};

use crate::limits::{Endpoint, LimitSource};
use crate::lookups::now_millis;
use crate::memory::{Readers, SystemReaders};
use crate::sandbox::SandboxEngine;
use crate::{AdoptTimes, hibernate, subscribers};

/// The replaceable dependencies of a server. A test names only what differs:
/// `Dependencies { gh: fake, ..Dependencies::default() }`.
#[derive(Clone)]
pub struct Dependencies {
    /// The wall clock of the scheduler, the scripts and the budgets, milliseconds since the epoch.
    pub clock: Arc<dyn Fn() -> u64 + Send + Sync>,
    /// What `repo.ensure`, `repo.list` and `repo.clone` use of GitHub.
    pub gh: Arc<dyn repos::Gh>,
    /// What `repo.list` and `repo.clone` list Azure DevOps with.
    pub az: Arc<dyn azure_devops::Runner + Send + Sync>,
    /// What `repo.clone` clones Azure DevOps repositories with.
    pub git: Arc<dyn repo_list::GitRunner>,
    /// The `gh` that the scheduler polls GitHub with (the triggers and the watched pull requests).
    pub github_runner: Arc<dyn github::Runner + Send + Sync>,
    /// Where the limit readings come from.
    pub limit_source: Arc<dyn LimitSource>,
    /// What `terminal.list` reads processes and ports with.
    pub readers: ProcessReaders,
    /// The program and arguments that hold the machine awake; it must wait on its standard input.
    pub awake_command: Vec<String>,
    /// The shared event directory: followed for `run.events` and given to the terminals as
    /// `AGENT_EVENTS_DIR`.
    pub events_dir: Option<PathBuf>,
    /// The `agent-scripts` runner of scheduled script runs; `None`: the installed one, looked for
    /// at each run.
    pub script_runner: Option<PathBuf>,
    /// The sandbox of the runs the server starts; `None`: `srt` with the server's home.
    pub sandbox_engine: Option<Arc<dyn SandboxEngine>>,
    /// The `poimen-server` that runs `sandbox-run`; `None`: this program.
    pub program: Option<String>,
    /// The times of the adoption of running terminals.
    pub adopt_times: AdoptTimes,
    /// How long a resumed agent has to report before the resume counts as failed.
    pub resume_timeout: Duration,
    /// How many events may wait for a subscriber before the server removes it and closes its
    /// connection.
    pub subscriber_queue: usize,
}

/// Reads the processes and the listening ports; only this crate has another one than the system's.
#[derive(Clone)]
pub struct ProcessReaders(pub(crate) Arc<dyn Readers>);

impl Default for Dependencies {
    fn default() -> Self {
        Self {
            clock: Arc::new(now_millis),
            gh: Arc::new(repos::SystemGh),
            az: Arc::new(azure_devops::SystemRunner),
            git: Arc::new(repo_list::SystemGit),
            github_runner: Arc::new(github::SystemRunner),
            limit_source: Arc::new(Endpoint::default()),
            readers: ProcessReaders(Arc::new(SystemReaders)),
            awake_command: keep_awake::platform_command(),
            events_dir: agent_events::shared_dir_here(),
            script_runner: None,
            sandbox_engine: None,
            program: None,
            adopt_times: AdoptTimes::default(),
            resume_timeout: hibernate::RESUME_TIMEOUT,
            subscriber_queue: subscribers::SUBSCRIBER_QUEUE,
        }
    }
}
