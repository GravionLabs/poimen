//! The systemd scope a new host is started in (#2097), so that a kill of one cgroup
//! (`systemd-oomd`) ends one terminal and not the server with all of them.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use poimen_core::systemd_scope::{booted, find, under_user_manager};

/// How this server starts its hosts.
pub(super) struct Scoping {
    pub systemd_run: SystemdRun,
    /// Whether the log already says why a host got no scope of its own.
    pub said: AtomicBool,
    /// Scopes named so far, for unique unit names.
    pub units: AtomicU64,
}

/// Whether there is a `systemd-run` to start a host with.
pub(super) enum SystemdRun {
    /// Not Linux: there are no scopes, and nothing to say about it.
    NotLinux,
    /// No scope, for this reason.
    Missing(&'static str),
    At(PathBuf),
}

impl Scoping {
    pub fn new(systemd_run: SystemdRun) -> Self {
        Scoping {
            systemd_run,
            said: AtomicBool::new(false),
            units: AtomicU64::new(0),
        }
    }

    /// The scoping of this server process, looked up once.
    pub fn of_this_server() -> &'static Scoping {
        static SCOPING: OnceLock<Scoping> = OnceLock::new();
        SCOPING.get_or_init(|| Scoping::new(detect()))
    }

    /// The next number for a unit name.
    pub fn next_unit(&self) -> u64 {
        self.units.fetch_add(1, Ordering::Relaxed)
    }
}

fn detect() -> SystemdRun {
    // A runtime check, so that everything here is built on every system.
    if !cfg!(target_os = "linux") {
        return SystemdRun::NotLinux;
    }
    if !booted() {
        return SystemdRun::Missing("this system does not run systemd");
    }
    let cgroup = std::fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
    if !under_user_manager(&cgroup) {
        return SystemdRun::Missing("the server does not run under the systemd user manager");
    }
    match find(&std::env::var("PATH").unwrap_or_default()) {
        Some(run) => SystemdRun::At(run),
        None => SystemdRun::Missing("systemd-run is not on the PATH"),
    }
}
