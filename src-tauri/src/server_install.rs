//! Install or update `poimen-server` on a Linux or macOS machine after a confirmation (ADR 0013, #865),
//! with the `poimen-pty-host` it starts its terminals in and the `agent-scripts` runner a script
//! pane runs (ADR 0019, #1316), and the `poimen` console when the release archive holds it
//! (#1018), and `srt`, which wraps sandboxed agents (ADR 0044). An older archive holds neither of
//! the last two: it installs the other three and leaves existing ones alone.
//!
//! Two phases, split by the user's confirmation:
//!
//! - [`prepare`] changes nothing on the machine: the read-only probe (`uname -sm`, `command -v`),
//!   and, here on this Mac, the download of the release archive of the app's own version and its
//!   check against `SHA256SUMS`. The result is a [`Plan`] with the exact commands.
//! - [`run`] (only after the confirmation) streams the archive through the machine's ssh into a
//!   staging directory, verifies the staged binaries by running `--version`, and only then moves
//!   them into `~/.local/bin`. A failing step stops, names ssh's output and removes the staging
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

use crate::machines::MachineConfig;

/// The repository whose releases carry the server archives.
const RELEASES: &str = "https://github.com/GravionLabs/poimen/releases/download";

/// What ssh's output may fill in an error.
const MAX_OUTPUT: usize = 4096;

/// A bound on a downloaded asset (the archives are tens of MiB, mostly `srt`).
const MAX_DOWNLOAD: usize = 128 * 1024 * 1024;

/// The staging directory of an install, inside the target directory (same file system for `mv`).
const STAGE: &str = "\"$HOME/.local/bin/.poimen-install\"";
const DIR: &str = "\"$HOME/.local/bin\"";

/// The line the verify step prints before the console's `--version`, only when one is staged.
const CONSOLE_MARKER: &str = "staged-console";
/// The same for `srt`.
const SRT_MARKER: &str = "staged-srt";
/// Printed instead when the staged `srt` does not run here; the line after it says so.
const SRT_SKIPPED_MARKER: &str = "skipped-srt";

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
    /// What runs on the machine, as shell text (run through `sh -c`).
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
    /// `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl` or `aarch64-apple-darwin`.
    pub target: &'static str,
    pub archive: String,
    pub origin: String,
    pub sha256: String,
    pub size: usize,
    /// The directory on the machine, as shown.
    pub dir: &'static str,
    pub server: String,
    pub host: String,
    /// The `agent-scripts` runner (`agent-scripts-rc` on rc).
    pub agent_scripts: String,
    /// The `poimen` console (`poimen-rc` on rc), installed when the archive holds it.
    pub console: String,
    /// `srt` (`srt-rc` on rc), installed when the archive holds it.
    pub srt: String,
    /// The `poimen-server` already on the machine's `PATH`, when there is one.
    pub existing: Option<String>,
    pub steps: Vec<PlanStep>,
}

/// A plan with the verified archive; the archive never leaves this process.
pub struct Prepared {
    pub plan: Plan,
    ssh: String,
    version: String,
    archive: Vec<u8>,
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
            "poimen installs the server only on Linux (x86_64, aarch64) and macOS (arm64); this machine reports {:?}",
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

/// `'text'` for `sh`.
fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// The file names of a channel's binaries in the release archive.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Names {
    server: String,
    host: String,
    agent_scripts: String,
    /// Optional in the archive.
    console: String,
    /// Optional in the archive.
    srt: String,
}

impl Names {
    fn of(channel: Channel) -> Self {
        Self {
            server: channel.named("poimen-server"),
            host: channel.named("poimen-pty-host"),
            agent_scripts: channel.named("agent-scripts"),
            console: channel.named("poimen"),
            srt: channel.named("srt"),
        }
    }
}

/// The steps with their exact commands for this channel's binaries.
fn steps(names: &Names) -> Vec<PlanStep> {
    let Names {
        server,
        host,
        agent_scripts: scripts,
        console,
        srt,
    } = names;
    vec![
        PlanStep {
            id: "mkdir",
            label: "Create the target directory",
            command: format!("mkdir -p {DIR} && rm -rf {STAGE} && mkdir {STAGE}"),
        },
        PlanStep {
            id: "copy",
            label: "Copy the archive and unpack it into a staging directory",
            command: format!("tar -xzf - -C {STAGE}"),
        },
        PlanStep {
            id: "verify",
            label: "Check the staged binaries (--version)",
            command: format!(
                "cd {STAGE} && chmod 755 {server} {host} {scripts} && ./{server} --version && ./{host} --version && ./{scripts} --version && if [ -e {srt} ]; then chmod 755 {srt} && if v=$(./{srt} --version) && [ -n \"$v\" ]; then echo {SRT_MARKER} && echo \"$v\"; else rm -f {srt} && echo {SRT_SKIPPED_MARKER} && echo \"{srt} does not run on this machine and was not installed; sandboxed agents need it\"; fi; fi && if [ -e {console} ]; then chmod 755 {console} && echo {CONSOLE_MARKER} && ./{console} --version; fi"
            ),
        },
        PlanStep {
            id: "move",
            label: "Move them into place",
            command: format!(
                "{{ [ ! -e {STAGE}/{srt} ] || mv -f {STAGE}/{srt} {DIR}/{srt}; }} && {{ [ ! -e {STAGE}/{console} ] || mv -f {STAGE}/{console} {DIR}/{console}; }} && mv -f {STAGE}/{scripts} {DIR}/{scripts} && mv -f {STAGE}/{host} {DIR}/{host} && mv -f {STAGE}/{server} {DIR}/{server} && rmdir {STAGE}"
            ),
        },
        PlanStep {
            id: "path",
            label: "Check that a non-interactive ssh finds the new server first",
            command: format!("p=$(command -v {server}) && [ \"$p\" = {DIR}/{server} ]"),
        },
    ]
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
    let probe = format!("uname -sm; command -v {} || true", names.server);
    let out = remote
        .run(&machine.ssh, &format!("sh -c {}", quote(&probe)), None)
        .map_err(|e| e.to_string())?;
    if !out.ok {
        return Err(format!("ssh to {} failed: {}", machine.ssh, out.text));
    }
    let mut lines = out.text.lines();
    let target = target_of(lines.next().unwrap_or(""))?;
    let existing = lines
        .map(str::trim)
        .find(|l| l.starts_with('/'))
        .map(str::to_owned);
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
        dir: "~/.local/bin",
        steps: steps(&names),
        server: names.server,
        host: names.host,
        agent_scripts: names.agent_scripts,
        console: names.console,
        srt: names.srt,
        existing,
    };
    Ok(Prepared {
        plan,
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
    /// What a successful step left out, for the dialog.
    pub note: Option<String>,
}

/// The server is reachable by name on a non-interactive `PATH`, or only by its absolute path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    /// `None`: found by name. `Some(path)`: the connector must call this path.
    pub server_path: Option<String>,
}

fn sh(script: &str) -> String {
    format!("sh -c {}", quote(script))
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
        let mut lines = output.lines();
        let note = lines
            .any(|line| status == "ok" && line == SRT_SKIPPED_MARKER)
            .then(|| lines.next().map(str::to_owned))
            .flatten();
        on_step(&StepEvent {
            machine: plan.machine.clone(),
            step,
            status,
            output: output.to_owned(),
            note,
        });
    };
    let cleanup = || {
        let _ = remote.run(&prepared.ssh, &sh(&format!("rm -rf {STAGE}")), None);
    };
    for step in &plan.steps {
        event(step.id, "running", "");
        let input = (step.id == "copy").then_some(prepared.archive.as_slice());
        let result = remote.run(&prepared.ssh, &sh(&step.command), input);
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
            });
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
    Ok(Installed { server_path: None })
}

/// The staged server must report the app's version and protocol, the host its version, the
/// runner a version of its own (the tag of the git dependency, not the app's). `srt` follows them
/// with a marker and one line: its version (the checksum covers its content, the release's smoke
/// test its version) or why it was left out. A staged console, announced by [`CONSOLE_MARKER`]
/// last, must report the app's version.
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
    let mut marker = lines.next();
    if matches!(marker, Some(SRT_MARKER | SRT_SKIPPED_MARKER)) {
        lines.next();
        marker = lines.next();
    }
    if marker == Some(CONSOLE_MARKER) {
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

mod ssh;
pub use ssh::Ssh;

#[cfg(test)]
mod tests;
