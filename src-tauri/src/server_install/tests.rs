//! Tests of `server_install.rs`: ssh and the download are faked, nothing runs on a machine.

use super::*;
use std::sync::Mutex;

fn machine() -> MachineConfig {
    MachineConfig {
        name: "box".into(),
        ssh: "me@box".into(),
        repos_dir: "~/Source/{owner}/{repo}".into(),
        server_path: None,
    }
}

struct FakeFetch {
    archive: Vec<u8>,
    sums: String,
    urls: Mutex<Vec<String>>,
}

impl FakeFetch {
    fn new(archive: &[u8], version: &str, target: &str, hash: Option<String>) -> Self {
        let hash = hash.unwrap_or_else(|| hex(&Sha256::digest(archive)));
        Self {
            archive: archive.to_vec(),
            sums: format!(
                "{hash}  poimen-server-{version}-{target}.tar.gz\n{} other.dmg\n",
                "0".repeat(64)
            ),
            urls: Mutex::default(),
        }
    }
}

impl Fetch for FakeFetch {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        self.urls.lock().unwrap().push(url.to_owned());
        if url.ends_with("SHA256SUMS") {
            Ok(self.sums.clone().into_bytes())
        } else {
            Ok(self.archive.clone())
        }
    }
}

/// Answers by the first matching marker; records every call.
struct FakeRemote {
    calls: Mutex<Vec<(String, Option<usize>)>>,
    answers: Vec<(&'static str, Out)>,
}

impl FakeRemote {
    fn new(answers: Vec<(&'static str, Out)>) -> Self {
        Self {
            calls: Mutex::default(),
            answers,
        }
    }
    fn calls(&self) -> Vec<String> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .map(|c| c.0.clone())
            .collect()
    }
}

impl Remote for FakeRemote {
    fn run(&self, target: &str, command: &str, input: Option<&[u8]>) -> io::Result<Out> {
        assert_eq!(target, "me@box");
        self.calls
            .lock()
            .unwrap()
            .push((command.to_owned(), input.map(<[u8]>::len)));
        for (marker, out) in &self.answers {
            if command.contains(marker) {
                return Ok(out.clone());
            }
        }
        Ok(ok(""))
    }
}

fn ok(text: &str) -> Out {
    Out {
        ok: true,
        text: text.into(),
    }
}

fn fail(text: &str) -> Out {
    Out {
        ok: false,
        text: text.into(),
    }
}

const VERSION: &str = "0.18.0";

fn versions() -> String {
    format!(
        "{} {VERSION} (protocol {PROTOCOL_VERSION})\n{} {VERSION}\nagent-scripts 0.1.0",
        CHANNEL.named("poimen-server"),
        CHANNEL.named("poimen-pty-host")
    )
}

/// The verify output of an archive that holds the console, reporting `line`.
fn versions_with_console(line: &str) -> String {
    format!("{}\n{CONSOLE_MARKER}\n{line}", versions())
}

fn prepared(remote: &FakeRemote) -> Prepared {
    let fetch = FakeFetch::new(b"archive", VERSION, "x86_64-unknown-linux-musl", None);
    prepare(remote, &fetch, &machine(), VERSION).unwrap()
}

fn probe(uname: &str) -> FakeRemote {
    FakeRemote::new(vec![("uname", ok(uname))])
}

#[test]
fn maps_uname_to_the_release_target_and_refuses_the_rest() {
    assert_eq!(target_of("Linux x86_64"), Ok("x86_64-unknown-linux-musl"));
    assert_eq!(
        target_of("Linux aarch64\n"),
        Ok("aarch64-unknown-linux-musl")
    );
    assert_eq!(target_of("Linux arm64"), Ok("aarch64-unknown-linux-musl"));
    assert_eq!(target_of("Darwin arm64\n"), Ok("aarch64-apple-darwin"));
    for other in ["Darwin x86_64", "Linux riscv64", "", "FreeBSD amd64"] {
        let e = target_of(other).unwrap_err();
        assert!(e.contains("only on Linux"), "{e}");
        assert!(e.contains(other.trim()), "{e}");
    }
}

#[test]
fn a_beta_has_nothing_to_install() {
    assert!(
        unavailable("0.18.0-beta012")
            .unwrap()
            .contains("beta build")
    );
    assert_eq!(unavailable("0.18.0"), None);
    assert_eq!(unavailable("0.18.0-rc003"), None);
}

#[test]
fn reads_the_digest_of_one_archive_from_sha256sums() {
    let h = "a".repeat(64);
    let text = format!(
        "{h}  one.tar.gz\n{} *two.tar.gz\nbad  three.tar.gz\n",
        "B".repeat(64)
    );
    assert_eq!(expected_sum(&text, "one.tar.gz"), Some(h));
    assert_eq!(expected_sum(&text, "two.tar.gz"), Some("b".repeat(64)));
    assert_eq!(expected_sum(&text, "three.tar.gz"), None);
    assert_eq!(expected_sum(&text, "four.tar.gz"), None);
}

#[test]
fn prepare_probes_read_only_downloads_and_plans_the_exact_commands() {
    let remote = probe("Linux x86_64\n/usr/local/bin/poimen-server");
    let fetch = FakeFetch::new(b"archive", VERSION, "x86_64-unknown-linux-musl", None);
    let p = prepare(&remote, &fetch, &machine(), VERSION).unwrap();
    assert_eq!(remote.calls().len(), 1, "only the probe ran on the machine");
    assert!(remote.calls()[0].contains("uname -sm"));
    assert_eq!(p.plan.target, "x86_64-unknown-linux-musl");
    assert_eq!(
        p.plan.archive,
        "poimen-server-0.18.0-x86_64-unknown-linux-musl.tar.gz"
    );
    assert_eq!(
        p.plan.origin,
        "https://github.com/GravionLabs/poimen/releases/download/v0.18.0/poimen-server-0.18.0-x86_64-unknown-linux-musl.tar.gz"
    );
    assert_eq!(
        p.plan.existing.as_deref(),
        Some("/usr/local/bin/poimen-server")
    );
    assert_eq!(p.plan.dir, "~/.local/bin");
    let ids: Vec<_> = p.plan.steps.iter().map(|s| s.id).collect();
    assert_eq!(ids, ["mkdir", "copy", "verify", "move", "path"]);
    let tar = &p.plan.steps[1].command;
    assert!(tar.starts_with("tar -xzf - -C "), "{tar}");
    let scripts = CHANNEL.named("agent-scripts");
    assert_eq!(p.plan.agent_scripts, scripts);
    let verify = &p.plan.steps[2].command;
    assert!(
        verify.contains(&format!("./{scripts} --version")),
        "{verify}"
    );
    let moved = &p.plan.steps[3].command;
    assert!(
        moved.contains(&format!("{STAGE}/{scripts} {DIR}/{scripts}")),
        "{moved}"
    );
    assert_eq!(p.archive_len(), 7);
    assert_eq!(p.plan.sha256, hex(&Sha256::digest(b"archive")));
}

#[test]
fn a_missing_server_is_a_plan_without_an_existing_one() {
    let remote = probe("Linux aarch64");
    let fetch = FakeFetch::new(b"a", VERSION, "aarch64-unknown-linux-musl", None);
    let p = prepare(&remote, &fetch, &machine(), VERSION).unwrap();
    assert_eq!(p.plan.existing, None);
    assert!(
        p.plan
            .archive
            .ends_with("aarch64-unknown-linux-musl.tar.gz")
    );
}

#[test]
fn a_checksum_mismatch_stops_before_any_byte_reaches_the_machine() {
    let remote = probe("Linux x86_64");
    let fetch = FakeFetch::new(
        b"archive",
        VERSION,
        "x86_64-unknown-linux-musl",
        Some("1".repeat(64)),
    );
    let e = prepare(&remote, &fetch, &machine(), VERSION).err().unwrap();
    assert!(e.contains("does not match SHA256SUMS"), "{e}");
    assert!(remote.calls.lock().unwrap().iter().all(|c| c.1.is_none()));
}

#[test]
fn prepare_reports_a_failing_ssh_and_an_unsupported_machine() {
    let remote = FakeRemote::new(vec![("uname", fail("Permission denied (publickey)."))]);
    let fetch = FakeFetch::new(b"a", VERSION, "x86_64-unknown-linux-musl", None);
    let e = prepare(&remote, &fetch, &machine(), VERSION).err().unwrap();
    assert!(e.contains("Permission denied"), "{e}");
    assert!(fetch.urls.lock().unwrap().is_empty(), "nothing downloaded");

    let remote = probe("Darwin x86_64");
    let e = prepare(&remote, &fetch, &machine(), VERSION).err().unwrap();
    assert!(e.contains("only on Linux"), "{e}");
    assert!(e.contains("Darwin x86_64"), "{e}");
    assert!(fetch.urls.lock().unwrap().is_empty());
}

#[test]
fn a_mac_gets_the_darwin_archive_with_the_same_steps() {
    let fetch = FakeFetch::new(b"a", VERSION, "aarch64-apple-darwin", None);
    let plan = prepare(&probe("Darwin arm64"), &fetch, &machine(), VERSION)
        .unwrap()
        .plan;
    assert_eq!(
        plan.archive,
        "poimen-server-0.18.0-aarch64-apple-darwin.tar.gz"
    );
    assert_eq!(plan.steps, prepared(&probe("Linux x86_64")).plan.steps);
}

#[test]
fn a_release_without_the_archive_of_a_mac_fails_before_anything_is_sent() {
    let remote = probe("Darwin arm64");
    let fetch = FakeFetch::new(b"a", VERSION, "aarch64-unknown-linux-musl", None);
    let e = prepare(&remote, &fetch, &machine(), VERSION).err().unwrap();
    assert_eq!(
        e,
        "SHA256SUMS of v0.18.0 lists no poimen-server-0.18.0-aarch64-apple-darwin.tar.gz"
    );
    assert_eq!(remote.calls().len(), 1, "only the probe ran");
    assert_eq!(fetch.urls.lock().unwrap().len(), 1, "only SHA256SUMS");
}

#[test]
fn a_beta_is_refused_before_ssh_runs() {
    let remote = probe("Linux x86_64");
    let fetch = FakeFetch::new(b"a", "0.18.0-beta001", "x86_64-unknown-linux-musl", None);
    assert!(prepare(&remote, &fetch, &machine(), "0.18.0-beta001").is_err());
    assert!(remote.calls().is_empty());
}

#[test]
fn run_executes_every_step_in_order_and_sends_the_archive_only_to_the_copy() {
    let remote = FakeRemote::new(vec![
        ("uname", ok("Linux x86_64")),
        ("--version", ok(&versions())),
        (
            "command -v poimen",
            ok(&format!(
                "/home/me/.local/bin/{}",
                CHANNEL.named("poimen-server")
            )),
        ),
    ]);
    let p = prepared(&remote);
    let events = Mutex::new(Vec::new());
    let done = run(&remote, &p, &|e| {
        events.lock().unwrap().push((e.step, e.status));
    })
    .unwrap();
    assert_eq!(done.server_path, None);
    let calls = remote.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1 + 5, "probe plus five steps");
    let with_input: Vec<_> = calls.iter().filter(|c| c.1.is_some()).collect();
    assert_eq!(with_input.len(), 1);
    assert!(with_input[0].0.contains("tar -xzf"));
    assert_eq!(with_input[0].1, Some(7));
    let move_at = calls.iter().position(|c| c.0.contains("mv -f")).unwrap();
    let verify_at = calls
        .iter()
        .position(|c| c.0.contains("--version"))
        .unwrap();
    assert!(
        verify_at < move_at,
        "the staged binaries run before they are moved"
    );
    let events = events.lock().unwrap();
    assert_eq!(events.first(), Some(&("mkdir", "running")));
    assert_eq!(events.last(), Some(&("path", "ok")));
    assert!(events.iter().all(|e| e.1 != "failed"));
}

#[test]
fn a_server_missing_from_the_non_interactive_path_is_reached_by_its_absolute_path() {
    let remote = FakeRemote::new(vec![
        ("uname", ok("Linux x86_64")),
        ("--version", ok(&versions())),
        ("command -v poimen", fail("")),
    ]);
    let p = prepared(&remote);
    let done = run(&remote, &p, &|_| {}).unwrap();
    assert_eq!(
        done.server_path,
        Some(format!(
            "$HOME/.local/bin/{}",
            CHANNEL.named("poimen-server")
        ))
    );
}

#[test]
fn a_failed_step_shows_ssh_output_stops_and_removes_the_staging_directory() {
    let remote = FakeRemote::new(vec![
        ("uname", ok("Linux x86_64")),
        ("tar -xzf", fail("tar: Child returned status 1")),
    ]);
    let p = prepared(&remote);
    let events = Mutex::new(Vec::new());
    let e = run(&remote, &p, &|ev| {
        events
            .lock()
            .unwrap()
            .push((ev.step, ev.status, ev.output.clone()));
    })
    .unwrap_err();
    assert!(e.contains("tar: Child returned status 1"), "{e}");
    let calls = remote.calls();
    assert!(
        !calls.iter().any(|c| c.contains("mv -f")),
        "nothing is moved"
    );
    assert!(
        calls.last().unwrap().contains("rm -rf"),
        "the staging directory goes"
    );
    let events = events.lock().unwrap();
    assert_eq!(events.last().unwrap().0, "copy");
    assert_eq!(events.last().unwrap().1, "failed");
    assert!(events.last().unwrap().2.contains("tar: Child returned"));
}

#[test]
fn staged_binaries_of_another_version_or_protocol_are_never_moved() {
    for text in [
        format!("poimen-server 0.17.0 (protocol {PROTOCOL_VERSION})\npoimen-pty-host {VERSION}"),
        format!(
            "poimen-server {VERSION} (protocol {})\npoimen-pty-host {VERSION}",
            PROTOCOL_VERSION + 1
        ),
        format!("poimen-server {VERSION} (protocol {PROTOCOL_VERSION})\npoimen-pty-host 0.1.0"),
        // An archive without the runner, or one whose runner does not run as it.
        format!("poimen-server {VERSION} (protocol {PROTOCOL_VERSION})\npoimen-pty-host {VERSION}"),
        format!(
            "poimen-server {VERSION} (protocol {PROTOCOL_VERSION})\npoimen-pty-host {VERSION}\nsh: not found"
        ),
    ] {
        let remote = FakeRemote::new(vec![
            ("uname", ok("Linux x86_64")),
            ("--version", ok(&text)),
        ]);
        let p = prepared(&remote);
        let e = run(&remote, &p, &|_| {}).unwrap_err();
        assert!(e.contains("the old files stay"), "{e}");
        assert!(!remote.calls().iter().any(|c| c.contains("mv -f")));
    }
}

#[test]
fn the_install_expects_these_file_names_per_channel() {
    let names = |c| {
        let n = Names::of(c);
        [n.server, n.host, n.agent_scripts, n.console, n.srt]
    };
    assert_eq!(
        names(Channel::Stable),
        [
            "poimen-server",
            "poimen-pty-host",
            "agent-scripts",
            "poimen",
            "srt"
        ]
    );
    assert_eq!(
        names(Channel::Rc),
        [
            "poimen-server-rc",
            "poimen-pty-host-rc",
            "agent-scripts-rc",
            "poimen-rc",
            "srt-rc"
        ]
    );
}

#[test]
fn the_plan_names_the_console_and_verifies_it_before_the_move() {
    let p = prepared(&probe("Linux x86_64"));
    let console = CHANNEL.named("poimen");
    assert_eq!(p.plan.console, console);
    let verify = &p.plan.steps[2].command;
    assert!(
        verify.contains(&format!("./{console} --version")),
        "{verify}"
    );
    let moved = &p.plan.steps[3].command;
    assert!(
        moved.contains(&format!("{STAGE}/{console} {DIR}/{console}")),
        "{moved}"
    );
}

#[test]
fn a_staged_console_of_the_apps_version_is_installed() {
    let remote = FakeRemote::new(vec![
        ("uname", ok("Linux x86_64")),
        (
            "--version",
            ok(&versions_with_console(&format!("poimen {VERSION}"))),
        ),
    ]);
    let p = prepared(&remote);
    run(&remote, &p, &|_| {}).unwrap();
    assert!(remote.calls().iter().any(|c| c.contains("mv -f")));
}

#[test]
fn a_staged_console_of_another_version_stops_the_install() {
    for line in [
        "poimen 0.17.0".to_owned(),
        format!("poimen {VERSION}-rc001"),
        String::new(),
    ] {
        let remote = FakeRemote::new(vec![
            ("uname", ok("Linux x86_64")),
            ("--version", ok(&versions_with_console(&line))),
        ]);
        let p = prepared(&remote);
        let e = run(&remote, &p, &|_| {}).unwrap_err();
        assert!(e.contains("the old files stay"), "{e}");
        assert!(!remote.calls().iter().any(|c| c.contains("mv -f")));
        assert!(remote.calls().last().unwrap().contains("rm -rf"));
    }
}

/// The verify and move commands of the plan, run by a real `sh` on a temporary `HOME` with
/// scripts as the staged binaries. An older archive has neither the console nor `srt`.
#[cfg(unix)]
#[test]
fn the_commands_install_with_and_without_a_console_in_the_archive() {
    use std::os::unix::fs::PermissionsExt;

    let plan = prepared(&probe("Linux x86_64")).plan;
    for with_console in [false, true] {
        let home = tempfile::tempdir().unwrap();
        let bin = home.path().join(".local/bin");
        let stage = bin.join(".poimen-install");
        std::fs::create_dir_all(&stage).unwrap();
        std::fs::write(bin.join(&plan.console), "old").unwrap();
        let mut staged = vec![&plan.server, &plan.host, &plan.agent_scripts];
        if with_console {
            staged.extend([&plan.console, &plan.srt]);
        }
        for name in &staged {
            let file = stage.join(name);
            std::fs::write(&file, format!("#!/bin/sh\necho {name}\n")).unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let sh = |step: usize| {
            let out = gui_path::command(std::path::Path::new("sh"))
                .args(["-c", &plan.steps[step].command])
                .env("HOME", home.path())
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            String::from_utf8(out.stdout).unwrap()
        };
        assert_eq!(sh(2).contains(CONSOLE_MARKER), with_console);
        sh(3);
        assert!(!stage.exists());
        assert_eq!(bin.join(&plan.srt).exists(), with_console);
        assert!(bin.join(&plan.server).exists());
        let console = std::fs::read_to_string(bin.join(&plan.console)).unwrap();
        assert_eq!(console != "old", with_console, "{console}");
    }
}

#[test]
fn the_console_after_the_srt_lines_is_still_checked() {
    for (tail, installs) in [
        (format!("{SRT_MARKER}\n0.0.83"), true),
        (
            format!("{SRT_MARKER}\n0.0.83\n{CONSOLE_MARKER}\npoimen {VERSION}"),
            true,
        ),
        (
            format!("{SRT_MARKER}\n0.0.83\n{CONSOLE_MARKER}\npoimen 0.17.0"),
            false,
        ),
        (
            format!("{SRT_SKIPPED_MARKER}\nleft out\n{CONSOLE_MARKER}\npoimen 0.17.0"),
            false,
        ),
    ] {
        let remote = FakeRemote::new(vec![
            ("uname", ok("Linux x86_64")),
            ("--version", ok(&format!("{}\n{tail}", versions()))),
        ]);
        let p = prepared(&remote);
        assert_eq!(run(&remote, &p, &|_| {}).is_ok(), installs, "{tail}");
        assert_eq!(remote.calls().iter().any(|c| c.contains("mv -f")), installs);
    }
}

/// A glibc `srt` on a musl host: the loader is missing and `sh` exits 127.
#[cfg(unix)]
#[test]
fn a_staged_srt_that_does_not_run_is_left_out_and_the_rest_is_installed() {
    use std::os::unix::fs::PermissionsExt;

    let plan = prepared(&probe("Linux x86_64")).plan;
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join(".local/bin");
    let stage = bin.join(".poimen-install");
    std::fs::create_dir_all(&stage).unwrap();
    std::fs::write(bin.join(&plan.srt), "old").unwrap();
    for name in [
        &plan.server,
        &plan.host,
        &plan.agent_scripts,
        &plan.console,
        &plan.srt,
    ] {
        let code = if *name == plan.srt { 127 } else { 0 };
        let file = stage.join(name);
        std::fs::write(&file, format!("#!/bin/sh\necho {name}\nexit {code}\n")).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let sh = |step: usize| {
        let out = gui_path::command(std::path::Path::new("sh"))
            .args(["-c", &plan.steps[step].command])
            .env("HOME", home.path())
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let verified = sh(2);
    assert!(verified.contains(SRT_SKIPPED_MARKER), "{verified}");
    assert!(!verified.contains(SRT_MARKER), "{verified}");
    assert!(verified.contains(CONSOLE_MARKER), "{verified}");
    sh(3);
    assert!(!stage.exists());
    assert!(bin.join(&plan.server).exists());
    assert_eq!(std::fs::read_to_string(bin.join(&plan.srt)).unwrap(), "old");
}

#[test]
fn a_left_out_srt_is_noted_on_the_verify_step() {
    let text = format!(
        "{}\n{SRT_SKIPPED_MARKER}\nsrt was not installed",
        versions()
    );
    let remote = FakeRemote::new(vec![
        ("uname", ok("Linux x86_64")),
        ("--version", ok(&text)),
    ]);
    let p = prepared(&remote);
    let notes = Mutex::new(Vec::new());
    run(&remote, &p, &|e| {
        if let Some(note) = &e.note {
            notes.lock().unwrap().push((e.step, note.clone()));
        }
    })
    .unwrap();
    assert_eq!(
        *notes.lock().unwrap(),
        [("verify", "srt was not installed".to_owned())]
    );
}

#[test]
fn quote_survives_single_quotes() {
    assert_eq!(quote("a'b"), "'a'\\''b'");
}

#[test]
fn a_pending_plan_is_taken_once() {
    let remote = probe("Linux x86_64");
    let pending = Pending::default();
    pending.put(prepared(&remote));
    assert!(pending.take("box").is_some());
    assert!(pending.take("box").is_none());
}
