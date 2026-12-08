//! The install on a Windows machine (ADR 0035, #1612): the fake `Remote` for the flow, and on Unix
//! with `pwsh` the commands themselves, run on a temporary profile with scripts as the binaries.

use super::*;
use crate::server_install::windows;

const WINDOWS: &str = "x86_64-pc-windows-msvc";

/// A Windows machine: the answers of `rest` come first.
fn windows_box(rest: Vec<(&'static str, Out)>) -> FakeRemote {
    let mut answers = rest;
    answers.extend([
        ("echo $PSVersionTable", ok("5\r\n%OS%")),
        ("'arch='", ok("os=Windows_NT\r\narch=AMD64")),
    ]);
    FakeRemote::new(answers)
}

fn fetch() -> FakeFetch {
    FakeFetch::new(b"archive", VERSION, WINDOWS, None)
}

fn plan_on(remote: &FakeRemote) -> Prepared {
    prepare(remote, &fetch(), &machine(), VERSION).unwrap()
}

/// What `prepare` says about a machine it refuses; nothing may be downloaded or sent.
fn refusal(remote: &FakeRemote, machine: &MachineConfig) -> String {
    let fetch = fetch();
    let e = prepare(remote, &fetch, machine, VERSION).err().unwrap();
    assert!(fetch.urls.lock().unwrap().is_empty(), "nothing downloaded");
    let calls = remote.calls.lock().unwrap();
    assert!(calls.iter().all(|c| c.1.is_none()), "nothing sent");
    assert!(calls.len() <= 2, "only the probes ran: {calls:?}");
    e
}

#[test]
fn both_powershells_get_the_windows_archive_and_a_directory_per_version() {
    for major in ["5", "7", "8"] {
        let remote = FakeRemote::new(vec![
            ("echo $PSVersionTable", ok(&format!("{major}\r\n%OS%"))),
            (
                "'arch='",
                ok("os=Windows_NT\r\narch=AMD64\r\ncurrent=0.17.0"),
            ),
        ]);
        let plan = plan_on(&remote).plan;
        assert_eq!(remote.calls().len(), 2, "only the probes ran");
        assert_eq!(
            plan.archive,
            "poimen-server-0.18.0-x86_64-pc-windows-msvc.tar.gz"
        );
        let home = format!("%LOCALAPPDATA%\\{}", CHANNEL.named("poimen-server"));
        assert_eq!(plan.dir, format!("{home}\\machine\\0.18.0"));
        assert_eq!(plan.existing, Some(format!("{home}\\machine\\0.17.0")));
        assert_eq!(plan.server, CHANNEL.server_program(true));
        let ids: Vec<_> = plan.steps.iter().map(|s| s.id).collect();
        assert_eq!(ids, ["mkdir", "copy", "verify", "move", "clean"]);
    }
    assert_eq!(plan_on(&windows_box(vec![])).plan.existing, None);
}

#[test]
fn other_shells_on_windows_are_refused_with_the_command_that_changes_it() {
    let shells = [
        (
            "cmd",
            "$PSVersionTable.PSVersion.Major; echo Windows_NT",
            "",
        ),
        ("PowerShell 6", "6\r\n%OS%", ""),
        (
            "MINGW64_NT-10.0-26100",
            ".PSVersion.Major\n%OS%",
            "MINGW64_NT-10.0-26100 x86_64",
        ),
        (
            "CYGWIN_NT-10.0",
            ".PSVersion.Major\n%OS%",
            "CYGWIN_NT-10.0 x86_64",
        ),
    ];
    for (shell, probe, uname) in shells {
        let remote = FakeRemote::new(vec![
            ("echo $PSVersionTable", ok(probe)),
            ("uname", ok(uname)),
        ]);
        let e = refusal(&remote, &machine());
        assert!(e.contains(&format!("runs in {shell}")), "{e}");
        assert!(
            e.contains("Windows PowerShell 5.1 or PowerShell 7 or later"),
            "{e}"
        );
        assert!(
            e.contains("New-ItemProperty -Path HKLM:\\SOFTWARE\\OpenSSH -Name DefaultShell"),
            "{e}"
        );
    }
}

#[test]
fn arm64_powershell_elsewhere_and_a_repos_dir_windows_cannot_have_are_refused() {
    let arm = windows_box(vec![("'arch='", ok("os=Windows_NT\r\narch=ARM64"))]);
    let e = refusal(&arm, &machine());
    assert!(e.contains("only on x86_64") && e.contains("ARM64"), "{e}");

    let linux = windows_box(vec![("'arch='", ok("os="))]);
    let e = refusal(&linux, &machine());
    assert!(e.contains("only on Windows"), "{e}");

    let mut share = machine();
    share.repos_dir = "/srv/{owner}/{repo}".into();
    let e = refusal(&windows_box(vec![]), &share);
    assert!(e.contains("reposDir"), "{e}");
}

#[test]
fn a_release_without_the_windows_archive_fails_before_anything_is_sent() {
    let remote = windows_box(vec![]);
    let fetch = FakeFetch::new(b"a", VERSION, "x86_64-unknown-linux-musl", None);
    let e = prepare(&remote, &fetch, &machine(), VERSION).err().unwrap();
    assert_eq!(
        e,
        "SHA256SUMS of v0.18.0 lists no poimen-server-0.18.0-x86_64-pc-windows-msvc.tar.gz"
    );
    assert_eq!(remote.calls().len(), 2, "only the probes ran");
    assert_eq!(fetch.urls.lock().unwrap().len(), 1, "only SHA256SUMS");
}

#[test]
fn every_command_passes_sshd_and_both_powershells_as_one_line() {
    let plan = plan_on(&windows_box(vec![])).plan;
    let mut commands: Vec<String> = plan.steps.into_iter().map(|s| s.command).collect();
    commands.push(windows::cleanup(CHANNEL));
    commands.push(windows::system_probe(CHANNEL));
    for command in commands {
        for refused in ["\"", "\n", "&&", "||", "sh -c", "Stop-Process"] {
            assert!(!command.contains(refused), "{refused:?} in {command}");
        }
    }
}

#[test]
fn the_steps_run_in_order_and_an_old_version_that_stays_is_no_failure() {
    let remote = windows_box(vec![
        ("--version", ok(&versions().replace('\n', "\r\n"))),
        ("GetDirectories", fail("access denied")),
    ]);
    let p = plan_on(&remote);
    let done = run(&remote, &p, &|_| {}).unwrap();
    assert_eq!(
        done,
        Installed {
            server_path: None,
            windows: true
        }
    );
    let calls = remote.calls.lock().unwrap();
    assert_eq!(calls.len(), 2 + 5, "two probes plus five steps");
    assert!(
        calls[2..]
            .iter()
            .all(|c| c.0.starts_with("$ErrorActionPreference"))
    );
    let input: Vec<_> = calls.iter().map(|c| c.1).collect();
    assert_eq!(input, [None, None, None, Some(7), None, None, None]);
}

#[test]
fn a_failed_step_removes_the_staging_directory_and_moves_nothing_more() {
    let failures = [
        ("CopyTo", fail("tar.exe failed"), "tar.exe failed"),
        ("--version", ok("poimen-server 0.1.0"), "the old files stay"),
        ("current.new", fail("is running"), "is running"),
    ];
    for (at, out, text) in failures {
        let good = ("--version", ok(&versions()));
        let remote = windows_box(vec![(at, out), good]);
        let p = plan_on(&remote);
        let e = run(&remote, &p, &|_| {}).unwrap_err();
        assert!(e.contains(text), "{e}");
        let calls = remote.calls();
        assert_eq!(calls.last().unwrap(), &windows::cleanup(CHANNEL));
        assert!(calls[calls.len() - 2].contains(at), "{at} was the last");
    }
}

#[test]
fn powershell_quotes_survive_spaces_and_every_kind_of_single_quote() {
    assert_eq!(windows::quote("a b"), "'a b'");
    assert_eq!(
        windows::quote("O'Brien \u{2019}x"),
        "'O''Brien \u{2019}\u{2019}x'"
    );
}

/// The commands of the plan in a real PowerShell.
#[cfg(unix)]
mod commands {
    use super::*;
    use std::fs::{self, File};
    use std::io::Write;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::{Path, PathBuf};

    /// The user name of the profile has a space and a quote.
    const PROFILE: &str = "O'Brien \u{2019}Smith/AppData/Local";

    /// A profile directory and a `tar.exe`, with a `pwsh` in place of the ssh session.
    struct Machine {
        root: tempfile::TempDir,
        pwsh: PathBuf,
    }

    impl Remote for Machine {
        fn run(&self, _: &str, command: &str, input: Option<&[u8]>) -> io::Result<Out> {
            if command == windows::SHELL_PROBE {
                return Ok(ok("7\n%OS%"));
            }
            // The registry of the probe is not here.
            if command == windows::system_probe(CHANNEL) {
                return Ok(ok("os=Windows_NT\narch=AMD64"));
            }
            let mut child = gui_path::command(&self.pwsh)
                .args(["-NoProfile", "-Command", command])
                .env("LOCALAPPDATA", self.root.path().join(PROFILE))
                .env("SystemRoot", self.root.path())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()?;
            let mut stdin = child.stdin.take().unwrap();
            let _ = stdin.write_all(input.unwrap_or_default());
            drop(stdin);
            let out = child.wait_with_output()?;
            Ok(Out {
                ok: out.status.success(),
                text: join_output(&out.stdout, &out.stderr),
            })
        }
    }

    impl Machine {
        /// `None` where PowerShell is not installed (it is on the CI runners).
        fn new() -> Option<Self> {
            let path = gui_path::child_path();
            let pwsh = gui_path::resolve_program("pwsh", &path)?;
            let root = tempfile::tempdir().unwrap();
            fs::create_dir_all(root.path().join("System32")).unwrap();
            fs::create_dir_all(root.path().join(PROFILE)).unwrap();
            let tar = gui_path::resolve_program("tar", &path).unwrap();
            symlink(tar, root.path().join("System32/tar.exe")).unwrap();
            Some(Self { root, pwsh })
        }

        fn dir(&self) -> PathBuf {
            let dir = format!("{}/machine", CHANNEL.named("poimen-server"));
            self.root.path().join(PROFILE).join(dir)
        }

        fn server(&self, version: &str) -> PathBuf {
            self.dir().join(version).join(CHANNEL.server_program(true))
        }

        /// The names in the install directory, sorted.
        fn entries(&self) -> Vec<String> {
            let mut names: Vec<_> = fs::read_dir(self.dir())
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }

        fn current(&self) -> String {
            fs::read_to_string(self.dir().join("current")).unwrap()
        }

        /// An install of `version` by an earlier run.
        fn installed(&self, version: &str) {
            let server = self.server(version);
            fs::create_dir_all(server.parent().unwrap()).unwrap();
            fs::write(server, "old").unwrap();
            fs::write(self.dir().join("current"), version).unwrap();
        }

        fn install(&self, archive: &[u8]) -> Result<Installed, String> {
            let fetch = FakeFetch::new(archive, VERSION, WINDOWS, None);
            let p = prepare(self, &fetch, &machine(), VERSION).unwrap();
            run(self, &p, &|_| {})
        }
    }

    /// The archive of a release whose binaries print what they should.
    fn archive(console: bool) -> Vec<u8> {
        let stage = tempfile::tempdir().unwrap();
        let mut lines = vec![
            (
                "poimen-server",
                format!("poimen-server {VERSION} (protocol {PROTOCOL_VERSION})"),
            ),
            ("poimen-pty-host", format!("poimen-pty-host {VERSION}")),
            ("agent-scripts", "agent-scripts 0.1.0".into()),
        ];
        if console {
            lines.push(("poimen", format!("poimen {VERSION}")));
        }
        for (name, line) in lines {
            let file = stage.path().join(format!("{}.exe", CHANNEL.named(name)));
            fs::write(&file, format!("#!/bin/sh\necho '{line}'\n")).unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let out = gui_path::command(Path::new("tar"))
            .args(["-czf", "-", "-C"])
            .arg(stage.path())
            .arg(".")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        out.stdout
    }

    #[test]
    fn installs_next_to_a_running_version_and_removes_the_others() {
        let Some(m) = Machine::new() else { return };
        m.installed("0.16.0");
        m.installed("0.17.0");
        fs::create_dir(m.dir().join("mine")).unwrap();
        // .NET opens with a lock on Unix, so a locked file is refused as a running one on Windows.
        let running = File::open(m.server("0.17.0")).unwrap();
        running.lock().unwrap();

        m.install(&archive(true)).unwrap();
        assert_eq!(m.current(), "0.18.0");
        assert_eq!(m.entries(), ["0.17.0", "0.18.0", "current", "mine"]);
        assert!(m.server("0.18.0").exists());
    }

    #[test]
    fn a_first_install_needs_no_console_and_a_second_replaces_the_same_version() {
        let Some(m) = Machine::new() else { return };
        for _ in 0..2 {
            m.install(&archive(false)).unwrap();
            assert_eq!(m.entries(), ["0.18.0", "current"]);
            let files = fs::read_dir(m.dir().join("0.18.0")).unwrap().count();
            assert_eq!(files, 3, "the archive itself is gone");
            fs::write(m.server("0.18.0"), "broken").unwrap();
        }
    }

    #[test]
    fn a_running_server_of_the_same_version_stops_the_install_and_keeps_its_files() {
        let Some(m) = Machine::new() else { return };
        m.installed(VERSION);
        let running = File::open(m.server(VERSION)).unwrap();
        running.lock().unwrap();

        let e = m.install(&archive(true)).unwrap_err();
        assert!(e.contains("is running and Windows locks its file"), "{e}");
        assert!(e.contains("poimen stopped nothing"), "{e}");
        assert_eq!(m.entries(), ["0.18.0", "current"], "no staging directory");
        assert_eq!(fs::read_to_string(m.server(VERSION)).unwrap(), "old");
    }

    #[test]
    fn a_failure_after_the_move_puts_the_old_files_back() {
        let Some(m) = Machine::new() else { return };
        m.installed(VERSION);
        // The new `current` cannot be written.
        fs::create_dir(m.dir().join("current.new")).unwrap();

        let e = m.install(&archive(true)).unwrap_err();
        assert!(e.contains("Move them into place"), "{e}");
        assert_eq!(m.entries(), ["0.18.0", "current", "current.new"]);
        assert_eq!(fs::read_to_string(m.server(VERSION)).unwrap(), "old");
        assert_eq!(m.current(), VERSION);
    }

    #[test]
    fn an_archive_that_is_damaged_or_does_not_unpack_changes_nothing() {
        let Some(m) = Machine::new() else { return };
        m.installed("0.17.0");
        let e = m.install(b"not an archive").unwrap_err();
        assert!(e.contains("tar.exe failed"), "{e}");

        let fetch = FakeFetch::new(&archive(true), VERSION, WINDOWS, None);
        let mut p = prepare(&m, &fetch, &machine(), VERSION).unwrap();
        p.archive.truncate(100);
        let e = run(&m, &p, &|_| {}).unwrap_err();
        assert!(e.contains("did not arrive intact"), "{e}");

        assert_eq!(m.entries(), ["0.17.0", "current"]);
        assert_eq!(m.current(), "0.17.0");
    }
}
