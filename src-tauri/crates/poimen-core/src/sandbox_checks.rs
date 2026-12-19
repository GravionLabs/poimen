//! The dependencies of the agent sandbox (ADR 0044), as `poimen doctor` and the app's sandbox
//! settings show them. The sandbox is off by default, so what is missing is a warning, never an
//! error.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::gui_path;
use crate::sandbox_runtime::{self, Missing, PINNED_VERSION, Source, Srt};

/// Runs a program with arguments and returns its stdout, or why it failed.
pub type Run<'a> = dyn Fn(&Path, &[&str]) -> Result<String, String> + 'a;

/// One check: `ok` is false for a warning.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Check {
    pub id: &'static str,
    pub ok: bool,
    pub detail: String,
    /// The command that fixes a warning; several lines when the package manager is not known.
    pub fix: Option<String>,
}

fn check(id: &'static str, ok: bool, detail: impl Into<String>) -> Check {
    Check {
        id,
        ok,
        detail: detail.into(),
        fix: None,
    }
}

fn fixed_by(id: &'static str, detail: impl Into<String>, fix: String) -> Check {
    Check {
        fix: Some(fix),
        ..check(id, false, detail)
    }
}

/// Reads a text file of the system, `None` when it cannot.
pub type ReadFile<'a> = dyn Fn(&Path) -> Option<String> + 'a;

const OS_RELEASE: &str = "/etc/os-release";

/// The package manager family of a Linux distribution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Distro {
    Debian,
    Fedora,
    Arch,
    Unknown,
}

impl Distro {
    /// From the `ID` of `os-release`, else the first known word of its `ID_LIKE`.
    fn of(os_release: &str) -> Distro {
        let values = |key: &str| {
            os_release
                .lines()
                .find_map(|l| l.trim().strip_prefix(key)?.strip_prefix('='))
                .unwrap_or_default()
                .trim_matches(['"', '\''])
                .split_whitespace()
        };
        values("ID")
            .chain(values("ID_LIKE"))
            .find_map(|id| match id {
                "debian" | "ubuntu" => Some(Distro::Debian),
                "fedora" | "rhel" => Some(Distro::Fedora),
                "arch" => Some(Distro::Arch),
                _ => None,
            })
            .unwrap_or(Distro::Unknown)
    }

    fn install(self, package: &str) -> String {
        let apt = format!("sudo apt install {package}");
        let dnf = format!("sudo dnf install {package}");
        let pacman = format!("sudo pacman -S {package}");
        match self {
            Distro::Debian => apt,
            Distro::Fedora => dnf,
            Distro::Arch => pacman,
            Distro::Unknown => [apt, dnf, pacman].join("\n"),
        }
    }
}

/// `running` is older than `own` (numeric `x.y.z`, a pre-release suffix ignored).
fn is_older(running: &str, own: &str) -> bool {
    fn parse(v: &str) -> Option<Vec<u64>> {
        v.split(['-', '+'])
            .next()?
            .split('.')
            .map(|p| p.parse().ok())
            .collect()
    }
    matches!((parse(running), parse(own)), (Some(r), Some(o)) if r < o)
}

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
        distro: Distro,
        srt: Result<Srt, Missing>,
        /// `None`: not on `PATH`; else the version `bwrap --version` printed, or why it failed.
        bwrap: Option<Result<String, String>>,
        socat: bool,
        rg: bool,
        /// The test run of `srt`; `None` while something it needs is missing or too old.
        run: Option<Result<(), String>>,
    },
}

impl Probe {
    /// The `srt` whose test run worked on Linux, else `None`.
    pub fn usable_srt(&self) -> Option<&Path> {
        match self {
            Probe::Linux {
                srt: Ok(srt),
                run: Some(Ok(())),
                ..
            } => Some(&srt.path),
            _ => None,
        }
    }
}

/// Looks for `srt` as the server does and for the other dependencies on `path`; when all are
/// there, runs `srt` once.
pub fn probe(
    os: &str,
    data_dir: Option<&Path>,
    path: &str,
    runner: &Run<'_>,
    read: &ReadFile<'_>,
) -> Probe {
    let find = |name: &str| gui_path::resolve_program(name, path);
    let srt = || {
        sandbox_runtime::lookup(os, data_dir, path, &|program| {
            runner(program, &["--version"])
        })
    };
    match os {
        "macos" => Probe::Macos { srt: srt() },
        "linux" => {
            let bwrap = find("bwrap").map(|p| {
                runner(&p, &["--version"]).map(|out| {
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
            let os_release = read(Path::new(OS_RELEASE)).unwrap_or_default();
            Probe::Linux {
                distro: Distro::of(&os_release),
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

/// Runs `true` in the sandbox, which needs a working user namespace.
fn test_run(srt: &Path, runner: &Run<'_>) -> Result<(), String> {
    run_in_sandbox(srt, runner, &[], "true").map(drop)
}

/// Runs the shell `command` in the sandbox with the test settings and `deny_read` hidden, and
/// returns its stdout. The settings are a temporary file of this run, so the user's
/// `~/.srt-settings.json` plays no part.
pub fn run_in_sandbox(
    srt: &Path,
    runner: &Run<'_>,
    deny_read: &[&str],
    command: &str,
) -> Result<String, String> {
    let mut settings: serde_json::Value =
        serde_json::from_str(TEST_SETTINGS).expect("the test settings are JSON");
    settings["filesystem"]["denyRead"] = serde_json::json!(deny_read);
    let settings = write_settings(&settings.to_string())
        .map_err(|e| format!("cannot write the test settings: {e}"))?;
    let arg = settings.display().to_string();
    let result = runner(srt, &["--settings", &arg, "-c", command]);
    // Best effort: a leftover file in the temporary directory holds nothing of the user.
    let _ = std::fs::remove_file(&settings);
    result
}

fn write_settings(text: &str) -> std::io::Result<PathBuf> {
    // Two runs in one process (the doctor's test run and its WSL run) can get the same nanos.
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let count = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "poimen-doctor-srt-{}-{nanos}-{count}.json",
        std::process::id()
    ));
    let mut file = std::fs::File::create_new(&path)?;
    std::io::Write::write_all(&mut file, text.as_bytes())?;
    Ok(path)
}

fn found(id: &'static str, is_there: bool, distro: Distro, package: &str) -> Check {
    if is_there {
        check(id, true, "found on the login-shell PATH")
    } else {
        fixed_by(
            id,
            "not found on the login-shell PATH",
            distro.install(package),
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
            check(id, true, format!("version {PINNED_VERSION}, {source}"))
        }
        Err(why) => fixed_by(
            id,
            format!(
                "{}; the sandbox needs version {PINNED_VERSION}",
                why.reason(paths)
            ),
            "poimen sandbox setup".into(),
        ),
    }
}

fn bwrap_check(bwrap: &Option<Result<String, String>>, distro: Distro) -> Check {
    let id = "sandbox-bwrap";
    let fix = || distro.install("bubblewrap");
    match bwrap {
        None => found(id, false, distro, "bubblewrap"),
        Some(Err(_)) => fixed_by(id, "bwrap --version failed", fix()),
        Some(Ok(v)) if is_older(v, MIN_BWRAP) => fixed_by(
            id,
            format!("version {v} is too old, the sandbox needs {MIN_BWRAP}"),
            fix(),
        ),
        Some(Ok(v)) => check(id, true, format!("version {v}")),
    }
}

/// With `paths` false the output of `srt` is left out, because it can name directories.
fn run_check(run: &Option<Result<(), String>>, paths: bool) -> Check {
    let id = "sandbox-userns";
    match run {
        None => check(id, false, "not tested: fix the sandbox checks above first"),
        Some(Ok(())) => check(id, true, "a test run of srt worked"),
        Some(Err(e)) => {
            let why = match e.lines().find(|l| !l.trim().is_empty()) {
                Some(line) if paths => format!(": {}", line.trim()),
                _ => String::new(),
            };
            check(
                id,
                false,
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
            distro,
            srt,
            bwrap,
            socat,
            rg,
            run,
        } => vec![
            srt_check(srt, paths),
            bwrap_check(bwrap, *distro),
            found("sandbox-socat", *socat, *distro, "socat"),
            found("sandbox-rg", *rg, *distro, "ripgrep"),
            run_check(run, paths),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Linux system without any dependency, with this `/etc/os-release`.
    fn missing_all(os_release: Option<&str>) -> Vec<Check> {
        let read = |p: &Path| {
            (p == Path::new("/etc/os-release"))
                .then(|| os_release.map(str::to_owned))
                .flatten()
        };
        let runner = |_: &Path, _: &[&str]| Err("not run".to_owned());
        checks(&probe("linux", None, "", &runner, &read), true)
    }

    fn fix_of<'a>(checks: &'a [Check], id: &str) -> Option<&'a str> {
        checks.iter().find(|c| c.id == id).unwrap().fix.as_deref()
    }

    #[track_caller]
    fn assert_installs(os_release: &str, command: &str) {
        let checks = missing_all(Some(os_release));
        for (id, package) in [
            ("sandbox-bwrap", "bubblewrap"),
            ("sandbox-socat", "socat"),
            ("sandbox-rg", "ripgrep"),
        ] {
            assert_eq!(
                fix_of(&checks, id),
                Some(format!("{command} {package}").as_str()),
                "{os_release}"
            );
        }
    }

    #[test]
    fn debian_and_ubuntu_install_with_apt() {
        assert_installs("ID=debian\n", "sudo apt install");
        assert_installs("ID=ubuntu\nID_LIKE=debian\n", "sudo apt install");
        assert_installs(
            "ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n",
            "sudo apt install",
        );
    }

    #[test]
    fn fedora_and_rhel_install_with_dnf() {
        assert_installs("NAME=\"Fedora Linux\"\nID=fedora\n", "sudo dnf install");
        assert_installs(
            "ID=\"rocky\"\nID_LIKE=\"rhel centos fedora\"\n",
            "sudo dnf install",
        );
    }

    #[test]
    fn arch_installs_with_pacman() {
        assert_installs("ID=arch\n", "sudo pacman -S");
        assert_installs("ID=manjaro\nID_LIKE=arch\n", "sudo pacman -S");
    }

    #[test]
    fn an_unknown_distribution_gets_the_three_commands_on_lines_of_their_own() {
        for os_release in [Some("ID=void\n"), Some(""), None] {
            assert_eq!(
                fix_of(&missing_all(os_release), "sandbox-rg"),
                Some("sudo apt install ripgrep\nsudo dnf install ripgrep\nsudo pacman -S ripgrep"),
                "{os_release:?}"
            );
        }
    }

    #[test]
    fn the_detail_is_the_finding_without_the_command() {
        let checks = missing_all(Some("ID=debian\n"));
        let details: Vec<_> = checks.iter().map(|c| c.detail.as_str()).collect();
        assert_eq!(
            details,
            [
                format!("not found; the sandbox needs version {PINNED_VERSION}").as_str(),
                "not found on the login-shell PATH",
                "not found on the login-shell PATH",
                "not found on the login-shell PATH",
                "not tested: fix the sandbox checks above first",
            ]
        );
        assert_eq!(fix_of(&checks, "sandbox-srt"), Some("poimen sandbox setup"));
        assert_eq!(fix_of(&checks, "sandbox-userns"), None);
    }

    #[test]
    fn an_old_or_broken_bubblewrap_is_fixed_by_installing_it_and_a_failed_test_run_is_not() {
        let linux = |bwrap: Result<String, String>| Probe::Linux {
            distro: Distro::Arch,
            srt: Err(Missing::NotFound),
            bwrap: Some(bwrap),
            socat: true,
            rg: true,
            run: Some(Err("no user namespace".into())),
        };
        for (bwrap, detail) in [
            (
                Ok("0.4.1".to_owned()),
                "version 0.4.1 is too old, the sandbox needs 0.5.0",
            ),
            (Err("boom".to_owned()), "bwrap --version failed"),
        ] {
            let checks = checks(&linux(bwrap), true);
            assert_eq!(checks[1].detail, detail);
            assert_eq!(checks[1].fix.as_deref(), Some("sudo pacman -S bubblewrap"));
            assert_eq!(fix_of(&checks, "sandbox-socat"), None);
            assert_eq!(fix_of(&checks, "sandbox-userns"), None);
        }
    }
}
