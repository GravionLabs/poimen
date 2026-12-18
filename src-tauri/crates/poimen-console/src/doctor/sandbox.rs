//! The dependencies of the agent sandbox (ADR 0044). The sandbox is off by default, so what is
//! missing is a warning, never an error.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use poimen_core::gui_path;
use poimen_core::sandbox_runtime::{self, Missing, PINNED_VERSION, Source, Srt};

use super::collect::Runner;
use super::{Check, Status, check, is_older};

const MIN_BWRAP: &str = "0.5.0";

/// What `srt` needs to start: the settings of poimen on Linux. Without `allowAllUnixSockets` its
/// seccomp layer fails under Ubuntu's AppArmor user namespace restriction.
const TEST_SETTINGS: &str = r#"{"network":{"allowedDomains":[],"deniedDomains":[],"allowAllUnixSockets":true},"filesystem":{"denyRead":[],"allowWrite":[],"denyWrite":[]}}"#;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probe {
    /// No sandbox on this system: no checks.
    Unsupported,
    Macos {
        srt: Result<Srt, Missing>,
    },
    Linux {
        srt: Result<Srt, Missing>,
        /// `None`: not on `PATH`; else the version `bwrap --version` printed, or why it failed.
        bwrap: Option<Result<String, String>>,
        socat: bool,
        rg: bool,
        /// The test run of `srt`; `None` while something it needs is missing or too old.
        run: Option<Result<(), String>>,
    },
}

/// Looks for `srt` as the server does and for the other dependencies on `path`; when all are
/// there, runs `srt` once.
pub fn probe(os: &str, data_dir: Option<&Path>, path: &str, runner: &dyn Runner) -> Probe {
    let find = |name: &str| gui_path::resolve_program(name, path);
    let srt = || {
        sandbox_runtime::lookup(os, data_dir, path, &|program| {
            runner.run(program, &["--version"])
        })
    };
    match os {
        "macos" => Probe::Macos { srt: srt() },
        "linux" => {
            let bwrap = find("bwrap").map(|p| {
                runner.run(&p, &["--version"]).map(|out| {
                    out.split_whitespace()
                        .last()
                        .unwrap_or_default()
                        .to_string()
                })
            });
            let socat = find("socat").is_some();
            let rg = find("rg").is_some();
            let usable = matches!(&bwrap, Some(Ok(v)) if !is_older(v, MIN_BWRAP));
            let srt = srt();
            let run = srt
                .as_ref()
                .ok()
                .filter(|_| usable && socat && rg)
                .map(|srt| test_run(&srt.path, runner));
            Probe::Linux {
                srt,
                bwrap,
                socat,
                rg,
                run,
            }
        }
        _ => Probe::Unsupported,
    }
}

/// Runs `true` in the sandbox, which needs a working user namespace. The settings are a temporary
/// file of this run, so the user's `~/.srt-settings.json` plays no part.
fn test_run(srt: &Path, runner: &dyn Runner) -> Result<(), String> {
    let settings = write_settings().map_err(|e| format!("cannot write the test settings: {e}"))?;
    let arg = settings.display().to_string();
    let result = runner.run(srt, &["--settings", &arg, "-c", "true"]);
    // Best effort: a leftover file in the temporary directory holds nothing of the user.
    let _ = std::fs::remove_file(&settings);
    result.map(drop)
}

fn write_settings() -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let path = std::env::temp_dir().join(format!(
        "poimen-doctor-srt-{}-{nanos}.json",
        std::process::id()
    ));
    let mut file = std::fs::File::create_new(&path)?;
    std::io::Write::write_all(&mut file, TEST_SETTINGS.as_bytes())?;
    Ok(path)
}

fn install(package: &str) -> String {
    format!(
        "install: apt install {package} | dnf install {package} | pacman -S {package} (with sudo)"
    )
}

fn found(id: &str, is_there: bool, missing: &str) -> Check {
    if is_there {
        check(id, Status::Ok, "found on the login-shell PATH")
    } else {
        check(
            id,
            Status::Warning,
            format!("not found on the login-shell PATH, the sandbox needs it; {missing}"),
        )
    }
}

fn srt_check(srt: &Result<Srt, Missing>, paths: bool) -> Check {
    let id = "sandbox-srt";
    match srt {
        Ok(srt) => {
            let source = match srt.source {
                Source::DataDir => "installed by poimen",
                Source::Path => "found on the login-shell PATH",
            };
            check(
                id,
                Status::Ok,
                format!("version {PINNED_VERSION}, {source}"),
            )
        }
        Err(why) => check(
            id,
            Status::Warning,
            format!(
                "{}; the sandbox needs version {PINNED_VERSION}; install: poimen sandbox setup",
                why.reason(paths)
            ),
        ),
    }
}

fn bwrap_check(bwrap: &Option<Result<String, String>>) -> Check {
    let id = "sandbox-bwrap";
    match bwrap {
        None => found(id, false, &install("bubblewrap")),
        Some(Err(_)) => check(
            id,
            Status::Warning,
            format!("bwrap --version failed; {}", install("bubblewrap")),
        ),
        Some(Ok(v)) if is_older(v, MIN_BWRAP) => check(
            id,
            Status::Warning,
            format!(
                "version {v} is too old, the sandbox needs {MIN_BWRAP}; {}",
                install("bubblewrap")
            ),
        ),
        Some(Ok(v)) => check(id, Status::Ok, format!("version {v}")),
    }
}

/// With `paths` false the output of `srt` is left out, because it can name directories.
fn run_check(run: &Option<Result<(), String>>, paths: bool) -> Check {
    let id = "sandbox-userns";
    match run {
        None => check(
            id,
            Status::Warning,
            "not tested: fix the sandbox checks above first",
        ),
        Some(Ok(())) => check(id, Status::Ok, "a test run of srt worked"),
        Some(Err(e)) => {
            let why = match e.lines().find(|l| !l.trim().is_empty()) {
                Some(line) if paths => format!(": {}", line.trim()),
                _ => String::new(),
            };
            check(
                id,
                Status::Warning,
                format!(
                    "the test run of srt failed{why}; the system must allow bubblewrap user namespaces"
                ),
            )
        }
    }
}

pub fn checks(probe: &Probe, paths: bool) -> Vec<Check> {
    match probe {
        Probe::Unsupported => Vec::new(),
        Probe::Macos { srt } => vec![srt_check(srt, paths)],
        Probe::Linux {
            srt,
            bwrap,
            socat,
            rg,
            run,
        } => vec![
            srt_check(srt, paths),
            bwrap_check(bwrap),
            found("sandbox-socat", *socat, &install("socat")),
            found("sandbox-rg", *rg, &install("ripgrep")),
            run_check(run, paths),
        ],
    }
}
