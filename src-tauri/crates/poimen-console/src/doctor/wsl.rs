//! The WSL lines of `poimen doctor`: in a WSL distribution, interop must be unreachable from the
//! sandbox and the repositories of the spaces must lie where the sandbox does not hide them.
//!
//! What a sandbox hides comes from [`poimen_core::wsl`], the list the profiles use, so the test
//! run hides exactly that. What the probe reads of the system (`/proc`, variables) and runs comes
//! through a [`ReadFile`], a [`Var`] and a [`Runner`], so the checks are tested with fakes.

use std::path::{Path, PathBuf};

use poimen_core::gui_path;
use poimen_core::sandbox_checks::run_in_sandbox;
use poimen_core::wsl::{self, Hidden, ReadFile, Var};

use super::collect::Runner;
use super::{Check, Status, check};

/// The handler that starts Windows programs; newer WSL versions register the `-late` one.
const INTEROP: [&str; 2] = [
    "/proc/sys/fs/binfmt_misc/WSLInterop",
    "/proc/sys/fs/binfmt_misc/WSLInterop-late",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Interop {
    /// Windows programs do not start, not even outside the sandbox.
    Off,
    /// No `cmd.exe` was found to try.
    NoWindowsProgram,
    /// The sandbox itself does not run yet.
    NotTested,
    /// `cmd.exe` starts outside the sandbox and not inside it.
    Blocked,
    /// `cmd.exe` started inside the sandbox.
    Reachable,
    /// The sandbox run failed for a reason of the sandbox; its stderr.
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    pub interop: Interop,
    /// How many space directories were looked at.
    pub dirs: usize,
    /// Those of them the sandbox hides.
    pub hidden: Vec<String>,
    /// How many of `hidden` lie on a Windows drive; the others lie elsewhere under `/mnt`.
    pub on_windows: usize,
    /// The sandbox profile of the settings is `none`.
    pub sandbox_off: bool,
}

/// What the doctor reads of the machine for the WSL and sandbox lines.
pub struct System<'a> {
    pub read: &'a ReadFile<'a>,
    pub var: &'a Var<'a>,
    /// The sandbox profile of the settings is `none`.
    pub sandbox_off: bool,
}

fn interop_enabled(read: &ReadFile<'_>) -> bool {
    INTEROP
        .iter()
        .filter_map(|p| read(Path::new(p)))
        .any(|text| text.lines().next().is_some_and(|l| l.trim() == "enabled"))
}

/// `cmd.exe` on the login-shell `PATH`, else in the `System32` of a Windows drive.
fn cmd_exe(path: &str, mounts: &[PathBuf]) -> Option<PathBuf> {
    gui_path::resolve_program("cmd.exe", path).or_else(|| {
        let drives = mounts.iter().flat_map(|m| {
            let children = std::fs::read_dir(m).into_iter().flatten().flatten();
            std::iter::once(m.clone()).chain(children.map(|e| e.path()))
        });
        drives
            .map(|d| d.join("Windows/System32/cmd.exe"))
            .find(|p| p.is_file())
    })
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Tries `cmd.exe` outside the sandbox, then in a test run that hides what the profiles hide.
/// `srt` is the sandbox when its own test run worked, else `None`.
fn interop(
    read: &ReadFile<'_>,
    hidden: &Hidden,
    srt: Option<&Path>,
    path: &str,
    runner: &dyn Runner,
) -> Interop {
    if !interop_enabled(read) {
        return Interop::Off;
    }
    let Some(cmd) = cmd_exe(path, &hidden.paths) else {
        return Interop::NoWindowsProgram;
    };
    if runner.run(&cmd, &["/c", "exit 0"]).is_err() {
        return Interop::Off;
    }
    let Some(srt) = srt else {
        return Interop::NotTested;
    };
    // A marker tells a blocked start from a sandbox that does not run at all.
    let var = hidden.var.unwrap_or(wsl::HIDDEN_VAR);
    let command = format!(
        "if env -u {var} {} /c 'exit 0' >/dev/null 2>&1; then echo reachable; else echo blocked; fi",
        quote(&cmd.display().to_string())
    );
    let run = |program: &Path, args: &[&str]| runner.run(program, args);
    let deny: Vec<String> = hidden
        .paths
        .iter()
        .map(|p| p.display().to_string())
        .collect();
    let deny: Vec<&str> = deny.iter().map(String::as_str).collect();
    match run_in_sandbox(srt, &run, &deny, &command) {
        Ok(out) if out.trim() == "blocked" => Interop::Blocked,
        Ok(out) if out.trim() == "reachable" => Interop::Reachable,
        Ok(out) => Interop::Failed(format!("unexpected output: {}", out.trim())),
        Err(e) => Interop::Failed(e),
    }
}

/// The directories of the spaces in `server.json`: each `cwd` and the worktrees of a multi-repo
/// task.
pub fn space_dirs(state_file: &Path) -> Vec<String> {
    let Some(value) = std::fs::read(state_file)
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
    else {
        return Vec::new();
    };
    let spaces = value.get("spaces").and_then(|s| s.as_array());
    let mut dirs = Vec::new();
    for space in spaces.into_iter().flatten() {
        dirs.extend(space.get("cwd").and_then(|c| c.as_str()).map(str::to_owned));
        let repos = space.get("repos").and_then(|r| r.as_array());
        dirs.extend(
            repos
                .into_iter()
                .flatten()
                .filter_map(|r| r.get("path").and_then(|p| p.as_str()))
                .map(str::to_owned),
        );
    }
    dirs.sort();
    dirs.dedup();
    dirs
}

/// `None` when this is no WSL distribution. `srt` is the sandbox when its test run worked.
pub fn probe(
    os: &str,
    system: &System<'_>,
    srt: Option<&Path>,
    path: &str,
    dirs: &[String],
    runner: &dyn Runner,
) -> Option<Probe> {
    if os != "linux" {
        return None;
    }
    let hidden = wsl::hidden(system.read, system.var);
    if hidden.paths.is_empty() {
        return None;
    }
    let drives = wsl::windows_mounts(system.read);
    let held: Vec<String> = dirs
        .iter()
        .filter(|d| hidden.holding(Path::new(d)).is_some())
        .cloned()
        .collect();
    let on_windows = held
        .iter()
        .filter(|d| drives.iter().any(|m| Path::new(d).starts_with(m)))
        .count();
    Some(Probe {
        interop: interop(system.read, &hidden, srt, path, runner),
        dirs: dirs.len(),
        hidden: held,
        on_windows,
        sandbox_off: system.sandbox_off,
    })
}

fn interop_check(interop: &Interop, paths: bool) -> Check {
    let id = "sandbox-wsl-interop";
    let hidden = format!(
        "the sandbox hides {}, the interop sockets and {}",
        wsl::DRIVES,
        wsl::HIDDEN_VAR
    );
    match interop {
        Interop::Off => check(
            id,
            Status::Ok,
            "interop is off: Windows programs do not start",
        ),
        Interop::Blocked => check(
            id,
            Status::Ok,
            "a test run in the sandbox cannot start Windows programs",
        ),
        Interop::NotTested => check(
            id,
            Status::Warning,
            "not tested: fix the sandbox checks above first",
        ),
        Interop::NoWindowsProgram => check(
            id,
            Status::Warning,
            "not tested: cmd.exe was found neither on the login-shell PATH nor on a Windows drive",
        ),
        Interop::Reachable => check(
            id,
            Status::Warning,
            format!(
                "a test run in the sandbox started cmd.exe although {hidden}: sandboxed agents could \
                 run Windows programs; turn interop off for the distribution ([interop] \
                 enabled=false in /etc/wsl.conf), then run `wsl --shutdown` in Windows"
            ),
        ),
        Interop::Failed(e) => {
            let why = match e.lines().find(|l| !l.trim().is_empty()) {
                Some(line) if paths => format!(": {}", line.trim()),
                _ => String::new(),
            };
            check(
                id,
                Status::Warning,
                format!("the interop test run in the sandbox failed{why}; run poimen doctor again"),
            )
        }
    }
}

fn dirs_check(p: &Probe, paths: bool) -> Check {
    let id = "sandbox-wsl-repos";
    if p.hidden.is_empty() {
        return check(
            id,
            Status::Ok,
            format!(
                "{} space directories, none where the sandbox hides them",
                p.dirs
            ),
        );
    }
    let which = if paths {
        format!(" ({})", p.hidden.join(", "))
    } else {
        String::new()
    };
    let place = match p.on_windows {
        0 => format!("under {}", wsl::DRIVES),
        n if n == p.hidden.len() => "on a Windows drive".to_string(),
        _ => format!("on a Windows drive or under {}", wsl::DRIVES),
    };
    let count = format!(
        "{} of {} space directories lie {place}{which}",
        p.hidden.len(),
        p.dirs
    );
    if p.sandbox_off {
        return check(
            id,
            Status::Ok,
            format!(
                "{count}; the sandbox is off, so agents reach them, but a sandbox would hide them"
            ),
        );
    }
    let slow = if p.on_windows > 0 {
        " and git on a Windows drive is slow"
    } else {
        ""
    };
    check(
        id,
        Status::Warning,
        format!(
            "{count}: a sandboxed agent cannot reach them{slow}; clone the repository into your \
             Linux home (for example ~/src) and open that folder as the space"
        ),
    )
}

pub fn checks(probe: Option<&Probe>, paths: bool) -> Vec<Check> {
    match probe {
        None => Vec::new(),
        Some(p) => vec![interop_check(&p.interop, paths), dirs_check(p, paths)],
    }
}

// WSL is Linux; the tests build fake executables with Unix permissions.
#[cfg(all(test, unix))]
#[path = "wsl_tests.rs"]
mod tests;
