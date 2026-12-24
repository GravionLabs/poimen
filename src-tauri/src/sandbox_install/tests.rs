//! The plan of a remote `srt` install with ssh and the download faked: nothing runs on a machine
//! (only the generated shell text, locally in a temporary directory) and nothing touches the
//! network.

use std::io;
use std::path::Path;
use std::sync::Mutex;

use poimen_core::release_download::sha256_hex;

use super::*;

fn machine() -> MachineConfig {
    MachineConfig {
        name: "box".into(),
        ssh: "me@box".into(),
        repos_dir: "~/Source/{owner}/{repo}".into(),
        server_path: None,
    }
}

struct FakeFetch {
    sums: String,
    urls: Mutex<Vec<String>>,
}

impl FakeFetch {
    fn of(platform: &str, content: &[u8]) -> Self {
        Self {
            sums: format!("{}  srt-{platform}.tar.gz\n", sha256_hex(content)),
            urls: Mutex::default(),
        }
    }
}

impl Fetch for FakeFetch {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        self.urls.lock().unwrap().push(url.to_owned());
        Ok(if url.ends_with("SHA256SUMS") {
            self.sums.clone().into_bytes()
        } else {
            b"archive".to_vec()
        })
    }
}

/// Answers by the first matching marker; records every call and the length of its input.
struct FakeRemote {
    calls: Mutex<Vec<(String, Option<usize>)>>,
    answers: Vec<(&'static str, bool, String)>,
}

impl Remote for FakeRemote {
    fn run(&self, _: &str, command: &str, input: Option<&[u8]>) -> io::Result<Out> {
        self.calls
            .lock()
            .unwrap()
            .push((command.to_owned(), input.map(<[u8]>::len)));
        let answer = self.answers.iter().find(|a| command.contains(a.0));
        Ok(Out {
            ok: answer.is_none_or(|a| a.1),
            text: answer.map(|a| a.2.clone()).unwrap_or_default(),
        })
    }
}

fn remote(uname: &str, extra: &str) -> FakeRemote {
    FakeRemote {
        calls: Mutex::default(),
        answers: vec![(
            "uname",
            true,
            format!("{uname}\ndata=/home/me/.local/share/poimen{extra}"),
        )],
    }
}

fn with_verify(mut remote: FakeRemote, ok: bool, text: &str) -> FakeRemote {
    remote
        .answers
        .push(("--version </dev/null'", ok, text.into()));
    remote
}

fn plan_on(remote: &FakeRemote, platform: &str) -> Prepared {
    let fetch = FakeFetch::of(platform, b"archive");
    prepare(remote, &fetch, &machine(), "1.2.3").unwrap()
}

#[test]
fn the_plan_takes_the_asset_of_the_remote_target_and_writes_nothing() {
    for (uname, platform) in [
        ("Linux x86_64", "linux-x64"),
        ("Linux aarch64", "linux-arm64"),
        ("Darwin arm64", "macos-arm64"),
    ] {
        let remote = remote(uname, "");
        let prepared = plan_on(&remote, platform);
        let plan = &prepared.plan;
        assert_eq!(plan.archive, format!("srt-{platform}.tar.gz"));
        assert!(plan.origin.ends_with(&format!("/v1.2.3/{}", plan.archive)));
        assert_eq!(plan.dir, "/home/me/.local/share/poimen/srt");
        let ids: Vec<_> = plan.steps.iter().map(|s| s.id).collect();
        assert_eq!(ids, ["mkdir", "copy", "verify", "move", "prune"]);
        assert_eq!(remote.calls.lock().unwrap().len(), 1, "only the probe ran");
    }
}

#[test]
fn a_target_without_an_asset_says_so_and_downloads_and_sends_nothing() {
    for uname in ["Linux riscv64", "Darwin x86_64", "MINGW64_NT x86_64"] {
        let remote = remote(uname, "");
        let fetch = FakeFetch::of("linux-x64", b"archive");
        let why = prepare(&remote, &fetch, &machine(), "1.2.3").err().unwrap();
        assert!(why.contains("no srt for this machine"), "{why}");
        assert!(fetch.urls.lock().unwrap().is_empty());
        assert_eq!(remote.calls.lock().unwrap().len(), 1);
        assert_eq!(status(&remote, &machine()).unwrap().state, "unsupported");
    }
}

#[test]
fn a_wrong_checksum_sends_nothing() {
    let remote = remote("Linux x86_64", "");
    let fetch = FakeFetch::of("linux-x64", b"something else");
    let why = prepare(&remote, &fetch, &machine(), "1.2.3").err().unwrap();
    assert!(why.contains("does not match SHA256SUMS"), "{why}");
    assert!(why.ends_with("nothing was sent to box"), "{why}");
    assert_eq!(remote.calls.lock().unwrap().len(), 1);
}

#[test]
fn the_status_is_that_of_the_pinned_version() {
    let at = "/home/me/.local/share/poimen/srt";
    let state = |extra: String| status(&remote("Linux x86_64", &extra), &machine()).unwrap();
    assert_eq!(state(String::new()).state, "missing");
    let wrong = state("\nsrt=/usr/bin/srt\t0.0.1".into());
    assert_eq!(wrong.state, "missing");
    assert!(wrong.reason.unwrap().contains("version 0.0.1"));
    let broken = state("\nsrt=/usr/bin/srt".into());
    assert!(broken.reason.unwrap().contains("does not run"));
    let ready = state(format!(
        "\nsrt={at}/old/srt\t0.0.1\nsrt=/usr/bin/srt\t{PINNED_VERSION}"
    ));
    assert_eq!(
        (ready.state, ready.path.as_deref()),
        ("ready", Some("/usr/bin/srt"))
    );
}

#[test]
fn a_machine_that_has_srt_gets_no_plan() {
    let remote = remote(
        "Linux x86_64",
        &format!("\nsrt=/usr/bin/srt\t{PINNED_VERSION}"),
    );
    let fetch = FakeFetch::of("linux-x64", b"archive");
    let why = prepare(&remote, &fetch, &machine(), "1.2.3").err().unwrap();
    assert!(why.contains("already set up"), "{why}");
    assert!(fetch.urls.lock().unwrap().is_empty());
}

#[test]
fn the_run_sends_the_archive_once_and_removes_older_versions_last() {
    let remote = with_verify(remote("Linux x86_64", ""), true, PINNED_VERSION);
    let prepared = plan_on(&remote, "linux-x64");
    run(&remote, &prepared, &|_| {}).unwrap();
    let calls = remote.calls.lock().unwrap();
    let sent: Vec<_> = calls.iter().filter_map(|c| c.1).collect();
    assert_eq!(sent, [b"archive".len()]);
    assert!(calls.last().unwrap().0.contains("for e in *"));
}

#[test]
fn a_staged_srt_of_another_version_is_not_moved_into_place() {
    let remote = with_verify(remote("Linux x86_64", ""), true, "0.0.1");
    let prepared = plan_on(&remote, "linux-x64");
    let why = run(&remote, &prepared, &|_| {}).unwrap_err();
    assert!(why.contains("nothing was installed"), "{why}");
    let calls = remote.calls.lock().unwrap();
    assert!(!calls.iter().any(|c| c.0.contains("for e in *")));
    assert!(!calls.iter().any(|c| c.0.contains("/old")));
    assert!(calls.last().unwrap().0.contains("rm -rf"));
}

/// The generated shell, run by a local `sh` with a directory that needs quoting.
#[cfg(unix)]
#[test]
fn the_commands_install_atomically_and_keep_only_the_pinned_version() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("it's a dir/srt");
    let source = dir.path().join("source");
    std::fs::create_dir_all(root.join("0.0.1")).unwrap();
    std::fs::create_dir_all(root.join(PINNED_VERSION)).unwrap();
    std::fs::write(root.join(PINNED_VERSION).join("srt"), "broken").unwrap();
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(
        source.join("srt"),
        format!("#!/bin/sh\necho {PINNED_VERSION}\n"),
    )
    .unwrap();
    std::fs::set_permissions(source.join("srt"), PermissionsExt::from_mode(0o644)).unwrap();
    let archive = crate::test_env::command(Path::new("tar"), &source)
        .arg("-C")
        .arg(&source)
        .args(["-czf", "-", "srt"])
        .output()
        .unwrap()
        .stdout;

    let root_text = root.to_str().unwrap();
    for step in steps(root_text, &format!("{root_text}/.install-1-1")) {
        let mut child = crate::test_env::command(Path::new("sh"), &root)
            .args(["-c", &step.command])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        if step.id == "copy" {
            io::Write::write_all(&mut stdin, &archive).unwrap();
        }
        drop(stdin);
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{}", step.id);
        if step.id == "verify" {
            assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), PINNED_VERSION);
        }
    }
    let left: Vec<_> = std::fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(left, [PINNED_VERSION]);
    let installed = std::fs::read_to_string(root.join(PINNED_VERSION).join("srt")).unwrap();
    assert!(installed.starts_with("#!/bin/sh"), "{installed}");
}
