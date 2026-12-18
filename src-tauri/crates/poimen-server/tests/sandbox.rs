//! A real `srt` (ADR 0044) runs a command under `worktree`. Needs `srt` (on `PATH` or downloaded),
//! and on Linux bubblewrap, socat and ripgrep; skipped without `srt`, unless
//! `POIMEN_REQUIRE_SANDBOX` is set (CI).
#![cfg(unix)]

use std::collections::BTreeMap;
use std::io::Write;
use std::os::unix::net::UnixListener;
use std::thread;

use poimen_core::gui_path;
use poimen_server::sandbox::{self, Profile, SandboxStart, SrtEngine};

#[test]
fn worktree_writes_in_the_worktree_not_in_home_and_reaches_the_socket() {
    if let Err(why) = poimen_core::sandbox_runtime::find() {
        assert!(
            std::env::var_os("POIMEN_REQUIRE_SANDBOX").is_none(),
            "srt is required: {why}"
        );
        eprintln!("skipped: {why}");
        return;
    }
    // Not below /tmp, which the profile may write.
    let base = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let (home, repo) = (base.path().join("home"), base.path().join("repo"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&repo).unwrap();
    // A repository of its own, not the one the test is built in.
    let init = gui_path::command("git")
        .args(["init", "-q"])
        .current_dir(&repo)
        .status();
    assert!(init.unwrap().success());
    // A socket path is short, and outside what the profile writes.
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/dev/shm".into());
    let run = tempfile::tempdir_in(runtime).unwrap();
    let socket = run.path().join("s");
    let listener = UnixListener::bind(&socket).unwrap();
    thread::spawn(move || {
        for conn in listener.incoming() {
            let _ = conn.unwrap().write_all(b"pong\n");
        }
    });

    let script = r#"echo in > inside; echo out > "$HOME/outside"; socat -u "UNIX-CONNECT:$2" -; printf 'arg=%s\n' "$1""#;
    let odd = "a 'b' \"c\" $HOME\nd";
    let argv = ["sh", "-c", script, "sh", odd, socket.to_str().unwrap()].map(str::to_owned);
    let env = BTreeMap::new();
    let mut engine = SrtEngine::system(Some(home.clone()), base.path().join("settings"));
    engine.var = Box::new(|name| (name == "PATH").then(|| std::env::var(name).unwrap()));
    let wrapped = sandbox::wrap(
        &engine,
        &SandboxStart {
            profile: Profile::Worktree,
            id: "it",
            argv: &argv,
            cwd: &repo,
            env: &env,
            harness: "claude",
            socket: &socket,
            events_dir: None,
            write: &[],
            denials: None,
            hosts: &[],
        },
    )
    .unwrap();
    let out = gui_path::command(&wrapped.argv[0])
        .args(&wrapped.argv[1..])
        .envs(&wrapped.env)
        .env("HOME", &home)
        .current_dir(&repo)
        .output()
        .unwrap();
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert_eq!(stdout, format!("pong\narg={odd}\n"), "{stderr}");
    assert!(repo.join("inside").is_file(), "{stderr}");
    assert!(!home.join("outside").exists(), "{stderr}");
}
