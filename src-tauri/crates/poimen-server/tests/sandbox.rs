//! A real `srt` (ADR 0044) runs a command under `worktree`. Needs `srt` (on `PATH` or downloaded),
//! and on Linux bubblewrap, socat and ripgrep; the TLS test also `openssl` and `curl`. Skipped
//! without them, unless `POIMEN_REQUIRE_SANDBOX` is set (CI).
#![cfg(unix)]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::thread;

use poimen_core::gui_path;
use poimen_server::sandbox::{self, Profile, SandboxStart, Secret, SrtEngine, Wrapped};
use serde_json::Value;

/// Why the test cannot run here; `None` when it can. Panics instead where it must run (CI).
fn missing(programs: &[&str]) -> Option<String> {
    let path = std::env::var("PATH").unwrap_or_default();
    let why = match poimen_core::sandbox_runtime::find() {
        Err(why) => Some(why.to_string()),
        Ok(_) => (programs.iter())
            .find(|p| gui_path::resolve_program(p, &path).is_none())
            .map(|p| format!("{p} is not on the PATH")),
    };
    if let Some(why) = &why {
        assert!(
            std::env::var_os("POIMEN_REQUIRE_SANDBOX").is_none(),
            "the sandbox test is required: {why}"
        );
        eprintln!("skipped: {why}");
    }
    why
}

/// A home and a repository of their own, not below /tmp, which the profile may write.
fn dirs() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let base = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let (home, repo) = (base.path().join("home"), base.path().join("repo"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&repo).unwrap();
    let init = gui_path::command("git")
        .args(["init", "-q"])
        .current_dir(&repo)
        .status();
    assert!(init.unwrap().success());
    (base, home, repo)
}

fn engine(base: &Path, home: &Path) -> SrtEngine {
    let mut engine = SrtEngine::system(Some(home.to_owned()), base.join("settings"));
    engine.var = Box::new(|name| (name == "PATH").then(|| std::env::var(name).unwrap()));
    engine
}

/// Runs the wrapped command; its stdout, and its stderr for the message of a failure.
fn run(wrapped: &Wrapped, home: &Path, repo: &Path, env: &[(&str, &Path)]) -> (String, String) {
    let out = gui_path::command(&wrapped.argv[0])
        .args(&wrapped.argv[1..])
        .envs(&wrapped.env)
        .envs(env.iter().copied())
        .env("HOME", home)
        .current_dir(repo)
        .output()
        .unwrap();
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn worktree_writes_in_the_worktree_not_in_home_and_reaches_the_socket() {
    if missing(&[]).is_some() {
        return;
    }
    let (base, home, repo) = dirs();
    // A socket path is short, and outside what the profile writes.
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/dev/shm".into());
    let run_dir = tempfile::tempdir_in(runtime).unwrap();
    let socket = run_dir.path().join("s");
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
    let wrapped = sandbox::wrap(
        &engine(base.path(), &home),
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
            secrets: &[],
        },
    )
    .unwrap();
    let (stdout, stderr) = run(&wrapped, &home, &repo, &[]);
    assert_eq!(stdout, format!("pong\narg={odd}\n"), "{stderr}");
    assert!(repo.join("inside").is_file(), "{stderr}");
    assert!(!home.join("outside").exists(), "{stderr}");
}

/// `openssl s_server`, ended when dropped.
struct TlsHost(Child);

impl Drop for TlsHost {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A TLS host on a free local port with `cert`; returns once it accepts.
fn tls_host(dir: &Path, cert: &Path, key: &Path) -> (TlsHost, u16) {
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut child = gui_path::command("openssl")
        .args(["s_server", "-www", "-accept", &port.to_string()])
        .arg("-cert")
        .arg(cert)
        .arg("-key")
        .arg(key)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let stdout = BufReader::new(child.stdout.take().unwrap());
    let host = TlsHost(child);
    // It prints ACCEPT once it listens; its stdout ends when it failed.
    let ready = stdout.lines().map_while(Result::ok).any(|l| l == "ACCEPT");
    assert!(ready, "openssl s_server did not start on port {port}");
    (host, port)
}

#[test]
fn a_secrets_host_passes_the_terminating_proxy_and_another_host_is_tunnelled() {
    if missing(&["openssl", "curl"]).is_some() {
        return;
    }
    let (base, home, repo) = dirs();
    let (cert, key) = (base.path().join("cert.pem"), base.path().join("key.pem"));
    let made = gui_path::command("openssl")
        .args([
            "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
        ])
        .args(["-subj", "/CN=poimen test host"])
        .args([
            "-addext",
            "subjectAltName=DNS:secret.localhost,DNS:other.localhost",
        ])
        .arg("-keyout")
        .arg(&key)
        .arg("-out")
        .arg(&cert)
        .stderr(Stdio::null())
        .status();
    assert!(made.unwrap().success(), "openssl req");
    let (_host, port) = tls_host(base.path(), &cert, &key);

    // The user's hosts refuse a loopback name, so the settings are written for names of
    // their own and renamed below.
    let hosts = ["secret.poimen.test", "other.poimen.test"].map(str::to_owned);
    let secrets = [Secret {
        reference: "op://v/i/f".into(),
        hosts: vec!["secret.poimen.test".into()],
        env: "SECRET_TOKEN".into(),
    }];
    let script = r#"
        get() { code=$(curl -s -m 20 -o /dev/null --noproxy '' -w '%{http_code}' "$@"); echo "$code $?"; }
        get "https://secret.localhost:$1/"
        get --cacert "$2" "https://secret.localhost:$1/"
        get --cacert "$2" "https://other.localhost:$1/"
    "#;
    let port_text = port.to_string();
    let argv = ["sh", "-c", script, "sh", &port_text, cert.to_str().unwrap()].map(str::to_owned);
    let env = BTreeMap::new();
    let wrapped = sandbox::wrap(
        &engine(base.path(), &home),
        &SandboxStart {
            profile: Profile::Worktree,
            id: "tls",
            argv: &argv,
            cwd: &repo,
            env: &env,
            harness: "none",
            socket: Path::new("/nonexistent/poimen.sock"),
            events_dir: None,
            write: &[],
            denials: None,
            hosts: &hosts,
            secrets: &secrets,
        },
    )
    .unwrap();
    let file = &wrapped.files[0];
    let text = std::fs::read_to_string(file).unwrap();
    let mut settings: Value =
        serde_json::from_str(&text.replace(".poimen.test", ".localhost")).unwrap();
    let network = &mut settings["network"];
    assert_eq!(
        network["tlsTerminate"]["excludeDomains"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|h| h.as_str().is_some_and(|h| h.ends_with(".localhost")))
            .collect::<Vec<_>>(),
        ["other.localhost"]
    );
    // `srt` dials a `.localhost` name only to a loopback address that is allowed itself.
    let loopback = Value::from(format!("127.0.0.1:{port}"));
    network["allowedDomains"]
        .as_array_mut()
        .unwrap()
        .push(loopback);
    std::fs::write(file, settings.to_string()).unwrap();

    // `srt` checks the host's certificate on its own leg to the host.
    let (stdout, stderr) = run(&wrapped, &home, &repo, &[("NODE_EXTRA_CA_CERTS", &cert)]);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 3, "{stdout}\n{stderr}");
    // Terminated: the sandbox trusts the proxy's certificate, which is not the host's own.
    assert_eq!(lines[0], "200 0", "{stderr}");
    assert!(
        lines[1].starts_with("000 ") && lines[1] != "000 0",
        "{stdout}\n{stderr}"
    );
    // Tunnelled: the client sees the host's own certificate.
    assert_eq!(lines[2], "200 0", "{stderr}");
}
