//! Install or update `poimen-server` on a machine after a confirmation (ADR 0013, #865),
//! with the `poimen-pty-host` it starts its terminals in and the `agent-scripts` runner a script
//! pane runs (ADR 0019, #1316), and the `poimen` console when the release archive holds it
//! (#1018; an older archive installs the other three and leaves an existing console alone).
//!
//! Two phases, split by the user's confirmation:
//!
//! - [`prepare`] changes nothing on the machine: the read-only probe (which shell and system, the
//!   installed server), and, here on this Mac, the download of the release archive of the app's own version and its
//!   check against `SHA256SUMS`. The result is a [`Plan`] with the exact commands.
//! - [`run`] (only after the confirmation) streams the archive through the machine's ssh into a
//!   staging directory, verifies the staged binaries by running `--version`, and only then moves
//!   them into place: `~/.local/bin` on Linux and macOS (`posix.rs`), a directory per version in the
//!   user profile on Windows (`windows.rs`, ADR 0035). A failing step stops, names ssh's output and removes the staging
//!   directory; the old binaries stay. No process on the machine is stopped or signalled.
//!
//! Everything outside the process (ssh, the download) goes through [`Remote`] and [`Fetch`], which
//! the tests fake: no test runs ssh or touches the network.

use std::collections::HashMap;
use std::io;
use std::process::Stdio;
use std::sync::Mutex;

use poimen_client::protocol::{CHANNEL, Channel, PROTOCOL_VERSION};
use poimen_core::gui_path;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::machines::{MachineConfig, check_windows_repos_dir};

/// The repository whose releases carry the server archives.
const RELEASES: &str = "https://github.com/GravionLabs/poimen/releases/download";

/// What ssh's output may fill in an error.
const MAX_OUTPUT: usize = 4096;

/// A bound on a downloaded asset (the archives are a few MiB).
const MAX_DOWNLOAD: usize = 128 * 1024 * 1024;

/// The line the verify step prints before the console's `--version`, only when one is staged.
const CONSOLE_MARKER: &str = "staged-console";

/// The result of a command on the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Out {
    pub ok: bool,
    /// stdout and stderr, trimmed.
    pub text: String,
}

/// Runs one command on a machine over ssh, optionally feeding `input` to its stdin.
pub trait Remote: Send + Sync {
    fn run(&self, target: &str, command: &str, input: Option<&[u8]>) -> io::Result<Out>;
}

/// Downloads a public release asset.
pub trait Fetch: Send + Sync {
    fn get(&self, url: &str) -> Result<Vec<u8>, String>;
}

fn join_output(stdout: &[u8], stderr: &[u8]) -> String {
    let text = [stdout, stderr]
        .iter()
        .map(|b| String::from_utf8_lossy(b).trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    text.chars().take(MAX_OUTPUT).collect()
}

/// `curl` from the login-shell `PATH`: https only, redirects followed, no credential.
pub struct Curl;

impl Fetch for Curl {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        let program = gui_path::resolve_program("curl", &gui_path::child_path())
            .ok_or("curl is not on the PATH")?;
        let out = gui_path::command(&program)
            .args([
                "--fail",
                "--silent",
                "--show-error",
                "--location",
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--max-time",
                "300",
                "--max-filesize",
                &MAX_DOWNLOAD.to_string(),
                "--",
                url,
            ])
            .env("PATH", gui_path::child_path())
            .stdin(Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            let why = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            return Err(format!("download of {url} failed: {why}"));
        }
        Ok(out.stdout)
    }
}

/// One step of the install, as the dialog lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanStep {
    pub id: &'static str,
    pub label: &'static str,
    /// What runs on the machine: text for `sh -c`, on Windows for PowerShell.
    pub command: String,
}

/// What the confirmation shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub machine: String,
    pub ssh: String,
    pub version: String,
    /// `stable` or `rc`.
    pub channel: &'static str,
    /// `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`, `aarch64-apple-darwin` or
    /// `x86_64-pc-windows-msvc`.
    pub target: &'static str,
    pub archive: String,
    pub origin: String,
    pub sha256: String,
    pub size: usize,
    /// The directory on the machine, as shown.
    pub dir: String,
    pub server: String,
    pub host: String,
    /// The `agent-scripts` runner (`agent-scripts-rc` on rc).
    pub agent_scripts: String,
    /// The `poimen` console (`poimen-rc` on rc), installed when the archive holds it.
    pub console: String,
    /// The `poimen-server` already on the machine's `PATH` (on Windows the directory of the
    /// installed version), when there is one.
    pub existing: Option<String>,
    pub steps: Vec<PlanStep>,
}

/// A plan with the verified archive; the archive never leaves this process.
pub struct Prepared {
    pub plan: Plan,
    system: System,
    ssh: String,
    version: String,
    archive: Vec<u8>,
}

/// The system of a machine: which shell its commands are for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum System {
    Posix,
    Windows,
}

impl System {
    /// The ssh command that runs `script`; on Windows the shell of the connection is PowerShell.
    fn command(self, script: &str) -> String {
        match self {
            Self::Posix => posix::sh(script),
            Self::Windows => script.to_owned(),
        }
    }

    /// The ssh command that removes the staging directory.
    fn cleanup(self) -> String {
        match self {
            Self::Posix => self.command(&posix::cleanup()),
            Self::Windows => self.command(&windows::cleanup(CHANNEL)),
        }
    }
}

/// What the probe found on a machine.
struct Found {
    system: System,
    target: &'static str,
    existing: Option<String>,
}

/// `Some(reason)` when this build has nothing to install from: a beta has no release.
pub fn unavailable(version: &str) -> Option<String> {
    if version.contains("-beta") {
        return Some(format!(
            "poimen {version} is a beta build without a release, so there is no server archive to install"
        ));
    }
    None
}

/// The release target of `uname -sm`; any other machine is named in the error.
pub fn target_of(uname: &str) -> Result<&'static str, String> {
    match uname.split_whitespace().collect::<Vec<_>>().as_slice() {
        ["Linux", "x86_64"] => Ok("x86_64-unknown-linux-musl"),
        ["Linux", "aarch64" | "arm64"] => Ok("aarch64-unknown-linux-musl"),
        ["Darwin", "arm64"] => Ok("aarch64-apple-darwin"),
        _ => Err(format!(
            "poimen installs the server only on Linux (x86_64, aarch64), macOS (arm64) and Windows (x86_64); this machine reports {:?}",
            uname.trim()
        )),
    }
}

/// The hex digest of `name` in the text of a `SHA256SUMS` file (`<hex>  <name>`, `*` allowed).
pub fn expected_sum(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.trim().split_once(char::is_whitespace)?;
        let file = file.trim().trim_start_matches('*');
        (file == name && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    })
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// The file names of a channel's binaries in the release archive.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Names {
    server: String,
    host: String,
    agent_scripts: String,
    /// Optional in the archive.
    console: String,
}

impl Names {
    fn of(channel: Channel) -> Self {
        Self {
            server: channel.named("poimen-server"),
            host: channel.named("poimen-pty-host"),
            agent_scripts: channel.named("agent-scripts"),
            console: channel.named("poimen"),
        }
    }

    /// The names on Windows.
    fn exe(self) -> Self {
        let exe = |name: String| format!("{name}.exe");
        Self {
            server: exe(self.server),
            host: exe(self.host),
            agent_scripts: exe(self.agent_scripts),
            console: exe(self.console),
        }
    }
}

/// Detects the system of the machine (ADR 0035), read-only: PowerShell and `cmd` answer
/// [`windows::SHELL_PROBE`] in their own way, any other shell is asked with `uname -sm`.
fn detect(remote: &dyn Remote, machine: &MachineConfig, names: &Names) -> Result<Found, String> {
    let run = |command: &str| {
        remote
            .run(&machine.ssh, command, None)
            .map_err(|e| e.to_string())
    };
    // A shell that fails here (or an ssh that does) is asked again below, and that answer counts.
    if windows::is_powershell(&machine.name, &run(windows::SHELL_PROBE)?.text)? {
        let out = run(&windows::system_probe(CHANNEL))?;
        if !out.ok {
            return Err(format!("ssh to {} failed: {}", machine.ssh, out.text));
        }
        // The entry gets `os: windows` after the install and must be valid with it.
        check_windows_repos_dir(&machine.repos_dir)?;
        return Ok(Found {
            system: System::Windows,
            target: windows::target_of(&out.text)?,
            existing: windows::existing(CHANNEL, &out.text),
        });
    }
    let probe = format!("uname -sm; command -v {} || true", names.server);
    let out = run(&posix::sh(&probe))?;
    if !out.ok {
        return Err(format!("ssh to {} failed: {}", machine.ssh, out.text));
    }
    let mut lines = out.text.lines();
    let uname = lines.next().unwrap_or("");
    if ["MINGW", "MSYS", "CYGWIN"]
        .iter()
        .any(|s| uname.starts_with(s))
    {
        return Err(windows::refused_shell(&machine.name, uname.trim()));
    }
    Ok(Found {
        system: System::Posix,
        target: target_of(uname)?,
        existing: lines
            .map(str::trim)
            .find(|l| l.starts_with('/'))
            .map(str::to_owned),
    })
}

/// Probes the machine, downloads and verifies the archive and returns the plan. Nothing is
/// written on the machine.
pub fn prepare(
    remote: &dyn Remote,
    fetch: &dyn Fetch,
    machine: &MachineConfig,
    version: &str,
) -> Result<Prepared, String> {
    if let Some(why) = unavailable(version) {
        return Err(why);
    }
    let names = Names::of(CHANNEL);
    let Found {
        system,
        target,
        existing,
    } = detect(remote, machine, &names)?;
    let archive = format!("poimen-server-{version}-{target}.tar.gz");
    let base = format!("{RELEASES}/v{version}");
    let sums = fetch.get(&format!("{base}/SHA256SUMS"))?;
    let sums = String::from_utf8_lossy(&sums);
    let expected = expected_sum(&sums, &archive)
        .ok_or_else(|| format!("SHA256SUMS of v{version} lists no {archive}"))?;
    let bytes = fetch.get(&format!("{base}/{archive}"))?;
    let sha256 = hex(&Sha256::digest(&bytes));
    if sha256 != expected {
        return Err(format!(
            "{archive} does not match SHA256SUMS (expected {expected}, got {sha256}); nothing was sent to {}",
            machine.name
        ));
    }
    let (names, dir, steps) = match system {
        System::Posix => {
            let steps = posix::steps(&names);
            (names, "~/.local/bin".to_owned(), steps)
        }
        System::Windows => {
            let names = names.exe();
            let steps = windows::steps(CHANNEL, &names, version, &sha256);
            (names, windows::shown_dir(CHANNEL, version), steps)
        }
    };
    let plan = Plan {
        machine: machine.name.clone(),
        ssh: machine.ssh.clone(),
        version: version.to_owned(),
        channel: if CHANNEL.suffix().is_empty() {
            "stable"
        } else {
            "rc"
        },
        target,
        origin: format!("{base}/{archive}"),
        archive,
        sha256,
        size: bytes.len(),
        dir,
        steps,
        server: names.server,
        host: names.host,
        agent_scripts: names.agent_scripts,
        console: names.console,
        existing,
    };
    Ok(Prepared {
        plan,
        system,
        ssh: machine.ssh.clone(),
        version: version.to_owned(),
        archive: bytes,
    })
}

/// Progress of one step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepEvent {
    pub machine: String,
    pub step: &'static str,
    /// `running`, `ok` or `failed`.
    pub status: &'static str,
    /// ssh's output of a failed step, else the command's output.
    pub output: String,
}

/// How the connection reaches the installed server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    /// `None`: found by name. `Some(path)`: the connector must call this path.
    pub server_path: Option<String>,
    /// The machine runs Windows: the connector uses the command of ADR 0035.
    pub windows: bool,
}

/// Runs the confirmed plan. A failed step stops, removes the staging directory (nothing is
/// moved before the staged binaries ran) and returns the step and its output.
pub fn run(
    remote: &dyn Remote,
    prepared: &Prepared,
    on_step: &dyn Fn(&StepEvent),
) -> Result<Installed, String> {
    let plan = &prepared.plan;
    let event = |step: &'static str, status: &'static str, output: &str| {
        on_step(&StepEvent {
            machine: plan.machine.clone(),
            step,
            status,
            output: output.to_owned(),
        });
    };
    let cleanup = || {
        let _ = remote.run(&prepared.ssh, &prepared.system.cleanup(), None);
    };
    for step in &plan.steps {
        event(step.id, "running", "");
        let input = (step.id == "copy").then_some(prepared.archive.as_slice());
        let result = remote.run(
            &prepared.ssh,
            &prepared.system.command(&step.command),
            input,
        );
        let (ok, text) = match result {
            Ok(Out { ok, text }) => (ok, text),
            Err(e) => (false, e.to_string()),
        };
        // `path` is a question, not a requirement: a missing binary on the PATH is an answer.
        if step.id == "path" {
            event(step.id, "ok", &text);
            // Only the new binary first on the PATH counts; another one ahead of it is not it.
            return Ok(Installed {
                server_path: (!ok).then(|| format!("$HOME/.local/bin/{}", plan.server)),
                windows: false,
            });
        }
        // The new version is in place: an old one that cannot be removed is no failure.
        if step.id == windows::CLEAN {
            event(step.id, "ok", &text);
            continue;
        }
        let verified = if ok && step.id == "verify" {
            check_versions(&text, plan, &prepared.version)
        } else {
            Ok(())
        };
        match (ok, verified) {
            (true, Ok(())) => event(step.id, "ok", &text),
            (_, verified) => {
                let why = verified.err().unwrap_or_default();
                let output = [text.as_str(), why.as_str()]
                    .iter()
                    .filter(|s| !s.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join("\n");
                event(step.id, "failed", &output);
                cleanup();
                return Err(format!("{} failed: {output}", step.label));
            }
        }
    }
    Ok(Installed {
        server_path: None,
        windows: prepared.system == System::Windows,
    })
}

/// The staged server must report the app's version and protocol, the host its version, the
/// runner a version of its own (the tag of the git dependency, not the app's). A staged console,
/// announced by [`CONSOLE_MARKER`] after them, must report the app's version.
fn check_versions(text: &str, plan: &Plan, version: &str) -> Result<(), String> {
    let mut lines = text.lines();
    let server = lines.next().unwrap_or("");
    let host = lines.next().unwrap_or("");
    let scripts = lines.next().unwrap_or("");
    let protocol = format!("(protocol {PROTOCOL_VERSION})");
    if !server.contains(version) || !server.contains(&protocol) {
        return Err(format!(
            "{} reports {server:?}, expected version {version} {protocol}; the old files stay",
            plan.server
        ));
    }
    if !host.contains(version) {
        return Err(format!(
            "{} reports {host:?}, expected version {version}; the old files stay",
            plan.host
        ));
    }
    if !scripts.starts_with("agent-scripts ") {
        return Err(format!(
            "{} reports {scripts:?}, expected `agent-scripts <version>`; the old files stay",
            plan.agent_scripts
        ));
    }
    if lines.next() == Some(CONSOLE_MARKER) {
        let console = lines.next().unwrap_or("");
        // The console calls itself `poimen` on every channel.
        if console != format!("poimen {version}") {
            return Err(format!(
                "{} reports {console:?}, expected `poimen {version}`; the old files stay",
                plan.console
            ));
        }
    }
    Ok(())
}

/// The plans waiting for the confirmation, one per machine; a new plan replaces the old.
#[derive(Default)]
pub struct Pending(Mutex<HashMap<String, Prepared>>);

impl Pending {
    pub fn put(&self, prepared: Prepared) {
        self.lock().insert(prepared.plan.machine.clone(), prepared);
    }

    /// Takes the plan: a confirmed plan runs once.
    pub fn take(&self, machine: &str) -> Option<Prepared> {
        self.lock().remove(machine)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Prepared>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Reads the archive only to hand it to tests that need its length.
#[cfg(test)]
impl Prepared {
    fn archive_len(&self) -> usize {
        self.archive.len()
    }
}

mod posix;
mod ssh;
mod windows;
pub use ssh::Ssh;

#[cfg(test)]
mod tests;
