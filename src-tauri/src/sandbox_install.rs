//! Set up `srt` on a remote machine (ADR 0044) the way [`crate::server_install`] installs the
//! server: [`prepare`] only reads the machine and downloads the checked archive here, [`run`]
//! (after the confirmation) copies it over ssh into the machine's data directory. The machine
//! needs no internet.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use poimen_client::protocol::{CHANNEL, Channel};
use poimen_core::sandbox_runtime::{self, Missing, PINNED_VERSION, Source};
use serde::Serialize;

use crate::machines::MachineConfig;
use crate::server_install::{Fetch, Out, PlanStep, Remote, StepEvent, quote, sh, target_of};

/// Whether a computer has a usable `srt`, as the app shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// `ready`, `missing` (also a wrong version) or `unsupported`.
    pub state: &'static str,
    /// The pinned version: the one that is there, or the one to set up.
    pub version: &'static str,
    /// Where the usable one is.
    pub path: Option<String>,
    /// Why there is none.
    pub reason: Option<String>,
    /// There is an `srt` of another version: the setup is an update.
    pub outdated: bool,
}

impl Status {
    /// Of the lookup of `sandbox_runtime`.
    pub fn of(found: Result<sandbox_runtime::Srt, Missing>) -> Self {
        let outdated = matches!(found, Err(Missing::WrongVersion { .. }));
        let (state, path, reason) = match found {
            Ok(srt) => ("ready", Some(srt.path.display().to_string()), None),
            Err(Missing::Unsupported) => (
                "unsupported",
                None,
                Some("The sandbox is not available on Windows.".to_owned()),
            ),
            Err(why) => ("missing", None, Some(why.to_string())),
        };
        Self {
            state,
            version: PINNED_VERSION,
            path,
            reason,
            outdated,
        }
    }
}

/// What the probe read from a machine.
struct Probe {
    platform: &'static str,
    /// poimen's data directory on the machine, absolute.
    data_dir: String,
    found: Result<sandbox_runtime::Srt, Missing>,
}

/// The data directory as `sandbox_runtime::data_dir_from` picks it, then every `srt` the lookup
/// there would try, with what it reports.
fn probe_script(channel: Channel) -> String {
    let name = channel.named("poimen");
    format!(
        "uname -sm; cd /; d=\"${{XDG_DATA_HOME:-}}\"; case \"$d\" in /*) ;; *) d=\"$HOME/.local/share\" ;; esac; \
         printf 'data=%s\\n' \"$d/{name}\"; \
         for p in \"$d/{name}/srt/{PINNED_VERSION}/srt\" \"$(command -v srt || true)\"; do \
         case \"$p\" in /*) [ -f \"$p\" ] && printf 'srt=%s\\t%s\\n' \"$p\" \"$(\"$p\" --version </dev/null 2>/dev/null | head -n 1)\" ;; esac; \
         done; true"
    )
}

/// The `srt` platform of a machine, from the server install's target.
fn platform_of(uname: &str) -> Result<&'static str, String> {
    let platform = target_of(uname).ok().and_then(|target| {
        let os = if target.contains("-apple-") {
            "macos"
        } else {
            "linux"
        };
        sandbox_runtime::platform(os, target.split('-').next()?)
    });
    platform.ok_or_else(|| {
        format!(
            "there is no srt for this machine (it reports {:?}); nothing was sent",
            uname.trim()
        )
    })
}

fn probe(remote: &dyn Remote, machine: &MachineConfig) -> Result<Probe, String> {
    let out = remote
        .run(&machine.ssh, &sh(&probe_script(CHANNEL)), None)
        .map_err(|e| e.to_string())?;
    if !out.ok {
        return Err(format!("ssh to {} failed: {}", machine.ssh, out.text));
    }
    let platform = platform_of(out.text.lines().next().unwrap_or(""))?;
    let data_dir = out
        .text
        .lines()
        .find_map(|l| l.strip_prefix("data="))
        .filter(|d| d.starts_with('/'))
        .ok_or_else(|| format!("cannot read the data directory of {}", machine.name))?
        .to_owned();
    let downloaded = format!("{data_dir}/srt/{PINNED_VERSION}/srt");
    let mut found = Err(Missing::NotFound);
    for line in out.text.lines().filter_map(|l| l.strip_prefix("srt=")) {
        // The output is trimmed, so a last line without a version has no tab.
        let (path, version) = line.split_once('\t').unwrap_or((line, ""));
        let version = version.trim();
        if version == PINNED_VERSION {
            let source = if path == downloaded {
                Source::DataDir
            } else {
                Source::Path
            };
            found = Ok(sandbox_runtime::Srt {
                path: path.into(),
                source,
            });
            break;
        }
        if found == Err(Missing::NotFound) {
            found = Err(if version.is_empty() {
                Missing::DoesNotRun {
                    path: path.into(),
                    why: String::new(),
                }
            } else {
                Missing::WrongVersion {
                    path: path.into(),
                    found: version.to_owned(),
                }
            });
        }
    }
    Ok(Probe {
        platform,
        data_dir,
        found,
    })
}

/// Whether `machine` has a usable `srt`; a machine without an asset is `unsupported`.
pub fn status(remote: &dyn Remote, machine: &MachineConfig) -> Result<Status, String> {
    match probe(remote, machine) {
        Ok(p) => Ok(Status::of(p.found)),
        Err(why) if why.starts_with("there is no srt") => Ok(Status {
            state: "unsupported",
            version: PINNED_VERSION,
            path: None,
            reason: Some(why),
            outdated: false,
        }),
        Err(why) => Err(why),
    }
}

/// What the confirmation shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub machine: String,
    pub ssh: String,
    /// The `srt` version.
    pub version: &'static str,
    pub archive: String,
    pub origin: String,
    pub sha256: String,
    pub size: usize,
    /// `<data directory>/srt` on the machine.
    pub dir: String,
    pub steps: Vec<PlanStep>,
}

/// A plan with the verified archive; the archive never leaves this process.
pub struct Prepared {
    pub plan: Plan,
    stage: String,
    archive: Vec<u8>,
}

/// The install below `root`, staged in `stage` (a hidden directory inside it, named like the
/// local setup's, so that one removes what a broken connection left).
fn steps(root: &str, stage: &str) -> Vec<PlanStep> {
    let dir = quote(root);
    let stage = quote(stage);
    let target = quote(&format!("{root}/{PINNED_VERSION}"));
    vec![
        PlanStep {
            id: "mkdir",
            label: "Create the staging directory",
            command: format!("mkdir -p {dir} && mkdir {stage} && mkdir {stage}/unpacked"),
        },
        PlanStep {
            id: "copy",
            label: "Copy the archive and unpack it",
            command: format!("tar -xzf - -C {stage}/unpacked"),
        },
        PlanStep {
            id: "verify",
            label: "Check the staged srt (--version)",
            command: format!(
                "cd {stage}/unpacked && [ -f srt ] && [ ! -L srt ] && chmod 755 srt && ./srt --version </dev/null"
            ),
        },
        PlanStep {
            id: "move",
            label: "Move it into place",
            command: format!(
                "{{ [ ! -e {target} ] || mv {target} {stage}/old; }} && {{ mv {stage}/unpacked {target} || {{ [ ! -e {stage}/old ] || mv {stage}/old {target}; false; }}; }} && rm -rf {stage}"
            ),
        },
        PlanStep {
            id: "prune",
            label: "Remove older versions",
            command: format!(
                "cd {dir} && for e in *; do [ \"$e\" = {PINNED_VERSION} ] || rm -rf -- \"./$e\"; done"
            ),
        },
    ]
}

/// Probes the machine, downloads and verifies the archive and returns the plan. Nothing is
/// written on the machine.
pub fn prepare(
    remote: &dyn Remote,
    fetch: &dyn Fetch,
    machine: &MachineConfig,
    release: &str,
) -> Result<Prepared, String> {
    let probe = probe(remote, machine)?;
    if let Ok(srt) = probe.found {
        return Err(format!(
            "srt {PINNED_VERSION} is already set up on {}: {}",
            machine.name,
            srt.path.display()
        ));
    }
    let download = sandbox_runtime::download(fetch, release, probe.platform)
        .map_err(|why| format!("{why}; nothing was sent to {}", machine.name))?;
    let root = format!("{}/srt", probe.data_dir);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let stage = format!("{root}/.install-{}-{nanos}", std::process::id());
    Ok(Prepared {
        plan: Plan {
            machine: machine.name.clone(),
            ssh: machine.ssh.clone(),
            version: PINNED_VERSION,
            archive: download.asset,
            origin: download.url,
            sha256: download.sha256,
            size: download.bytes.len(),
            steps: steps(&root, &stage),
            dir: root,
        },
        stage,
        archive: download.bytes,
    })
}

/// Runs the confirmed plan. A failed step stops and removes the staging directory; an `srt` that
/// was there stays. Removing the older versions comes last and cannot fail the setup.
pub fn run(
    remote: &dyn Remote,
    prepared: &Prepared,
    on_step: &dyn Fn(&StepEvent),
) -> Result<(), String> {
    let plan = &prepared.plan;
    let event = |step: &'static str, status: &'static str, output: &str| {
        on_step(&StepEvent {
            machine: plan.machine.clone(),
            step,
            status,
            output: output.to_owned(),
        });
    };
    for step in &plan.steps {
        event(step.id, "running", "");
        let input = (step.id == "copy").then_some(prepared.archive.as_slice());
        let (ok, text) = match remote.run(&plan.ssh, &sh(&step.command), input) {
            Ok(Out { ok, text }) => (ok, text),
            Err(e) => (false, e.to_string()),
        };
        let wrong = ok && step.id == "verify" && text.trim() != PINNED_VERSION;
        if (ok && !wrong) || step.id == "prune" {
            event(step.id, "ok", &text);
            continue;
        }
        let output = match step.id {
            "verify" => format!(
                "{text}\nsrt {PINNED_VERSION} did not run on {} (the Linux builds need glibc); nothing was installed",
                plan.machine
            )
            .trim()
            .to_owned(),
            _ => text,
        };
        event(step.id, "failed", &output);
        let rm = format!("rm -rf {}", quote(&prepared.stage));
        let _ = remote.run(&plan.ssh, &sh(&rm), None);
        return Err(format!("{} failed: {output}", step.label));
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

#[cfg(test)]
mod tests;
