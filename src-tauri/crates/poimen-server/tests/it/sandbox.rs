//! A real `srt` (ADR 0044) runs a command under `worktree`. Needs `srt` (on `PATH` or downloaded),
//! and on Linux bubblewrap, socat and ripgrep; the TLS test also `openssl` and `curl`. Skipped
//! without them, unless `POIMEN_REQUIRE_SANDBOX` is set (CI).
#![cfg(unix)]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use poimen_core::gui_path;
use poimen_server::sandbox::{self, Profile, SandboxStart, Secret, SrtEngine, Wrapped};
use serde_json::Value;
use tokio_rustls::rustls;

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
    let init = crate::test_env::command("git", &home)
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

/// Runs the wrapped command with the engine's environment `engine_env` (also the values of its
/// secrets); its stdout, and its stderr for the message of a failure.
fn run(
    wrapped: &Wrapped,
    engine_env: &BTreeMap<String, String>,
    home: &Path,
    repo: &Path,
    env: &[(&str, &Path)],
) -> (String, String) {
    let out = crate::test_env::command(&wrapped.argv[0], home)
        .args(&wrapped.argv[1..])
        .envs(engine_env)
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
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let runtime = runtime.unwrap_or_else(|| match cfg!(target_os = "linux") {
        true => "/dev/shm".into(),
        // Not `TMPDIR`, which may be too long for a socket path.
        false => crate::server_dir::test_tmpdir::base(),
    });
    let run_dir = tempfile::tempdir_in(runtime).unwrap();
    let serve = |path: PathBuf, says: &'static [u8]| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&path).unwrap();
        thread::spawn(move || {
            for conn in listener.incoming() {
                let _ = conn.unwrap().write_all(says);
            }
        });
        path
    };
    let socket = serve(run_dir.path().join("box/b1/s"), b"pong\n");
    // The server's own, a terminal's and another sandbox's.
    for other in ["server.sock", "hosts/t1", "box/b2/s"] {
        serve(run_dir.path().join(other), b"open\n");
    }

    let script = r#"echo in > inside; echo out > "$HOME/outside"; read_socket() { if command -v socat >/dev/null; then socat -u "UNIX-CONNECT:$1" -; else nc -U "$1" </dev/null; fi; }
        read_socket "$2"
        dir=${2%/box/b1/s}
        for other in server.sock hosts/t1 box/b2/s; do read_socket "$dir/$other" 2>/dev/null; done
        rm -f "$dir/server.sock" 2>/dev/null; echo x > "$dir/planted" 2>/dev/null
        printf 'arg=%s\n' "$1""#;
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
            socket: Some(&socket),
            server_dir: Some(run_dir.path()),
            root: None,
            events_dir: None,
            write: &[],
            denials: None,
            hosts: &[],
            secrets: &[],
        },
    )
    .unwrap();
    let (stdout, stderr) = run(&wrapped, &wrapped.env, &home, &repo, &[]);
    assert_eq!(stdout, format!("pong\narg={odd}\n"), "{stderr}");
    assert!(repo.join("inside").is_file(), "{stderr}");
    assert!(run_dir.path().join("server.sock").exists());
    assert!(!run_dir.path().join("planted").exists());
    assert!(!home.join("outside").exists(), "{stderr}");
}

/// An agent commits in a linked worktree, adds a worktree and a submodule of its own, and cannot
/// point the repository to another configuration.
#[test]
fn a_linked_worktree_commits_and_keeps_its_configuration() {
    if missing(&[]).is_some() {
        return;
    }
    let (base, home, repo) = dirs();
    let base = base.path().canonicalize().unwrap();
    let git = |args: &[&str]| {
        let id = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
        let out = crate::test_env::command("git", &home)
            .args(id)
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(&repo)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
    };
    git(&["commit", "-q", "--allow-empty", "-m", "a"]);
    git(&["worktree", "add", "-q", "-b", "wt", "../wt"]);
    let worktree = base.join("wt");
    let script = r#"
        export GIT_CONFIG_GLOBAL=/dev/null GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@e GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@e
        echo x > file && git add file && git commit -q -m inside && echo committed
        git worktree add -q -b own ./own && git -C own commit -q --allow-empty -m own && echo worktree
        git init -q lib && git -C lib commit -q --allow-empty -m lib &&
            git -c protocol.file.allow=always submodule --quiet add ./lib sub 2>/dev/null
        test -d lib/.git && echo repository
        common=$(git rev-parse --path-format=absolute --git-common-dir)
        for file in .git "$common/config" "$common/worktrees/wt/commondir" "$common/worktrees/wt/gitdir" \
            "$common/worktrees/wt/config.worktree"; do
            (echo planted > "$file") 2>/dev/null && echo "wrote $file"
        done
        mv "$common/worktrees/wt" "$common/worktrees/old" 2>/dev/null && echo moved
        true
    "#;
    let argv = ["sh", "-c", script].map(str::to_owned);
    let wrapped = sandbox::wrap(
        &engine(&base, &home),
        &SandboxStart {
            profile: Profile::Worktree,
            id: "it",
            argv: &argv,
            cwd: &worktree,
            env: &BTreeMap::new(),
            harness: "claude",
            socket: None,
            server_dir: None,
            root: None,
            events_dir: None,
            write: &[],
            denials: None,
            hosts: &[],
            secrets: &[],
        },
    )
    .unwrap();
    let (stdout, stderr) = run(&wrapped, &wrapped.env, &home, &worktree, &[]);
    assert_eq!(stdout, "committed\nworktree\nrepository\n", "{stderr}");
    // The agent's worktree and commits are read outside, the repository it made is not.
    let records = poimen_core::sandbox_roots::load_from(&base.join("settings"));
    let head = |dir: &str| {
        let args = ["log", "-1", "--format=%s"];
        let git = poimen_core::git_command::git_with(&records, worktree.join(dir), &args);
        git.map(|mut git| git.output().unwrap().stdout)
    };
    assert_eq!(head("").unwrap(), b"inside\n");
    assert_eq!(head("own").unwrap(), b"own\n");
    assert!(head("lib").is_err());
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
    let mut child = crate::test_env::command("openssl", dir)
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

/// A certificate and its key (PEM) for `secret.localhost` and `other.localhost`.
fn certificate(dir: &Path) -> (PathBuf, PathBuf) {
    let (cert, key) = (dir.join("cert.pem"), dir.join("key.pem"));
    let made = crate::test_env::command("openssl", dir)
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
    (cert, key)
}

/// The settings of `wrapped` for the loopback host on `port`: the user's hosts refuse a loopback
/// name, so a test writes them for `*.poimen.test` and they are renamed to `*.localhost` here.
/// `srt` dials a `.localhost` name only to a loopback address that is allowed itself.
fn for_loopback(wrapped: &Wrapped, port: u16) -> Value {
    let file = &wrapped.files[0];
    let text = std::fs::read_to_string(file).unwrap();
    let mut settings: Value =
        serde_json::from_str(&text.replace(".poimen.test", ".localhost")).unwrap();
    let loopback = Value::from(format!("127.0.0.1:{port}"));
    settings["network"]["allowedDomains"]
        .as_array_mut()
        .unwrap()
        .push(loopback);
    std::fs::write(file, settings.to_string()).unwrap();
    settings
}

#[test]
fn a_secrets_host_passes_the_terminating_proxy_and_another_host_is_tunnelled() {
    if missing(&["openssl", "curl"]).is_some() {
        return;
    }
    let (base, home, repo) = dirs();
    let (cert, key) = certificate(base.path());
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
            socket: None,
            server_dir: None,
            root: None,
            events_dir: None,
            write: &[],
            denials: None,
            hosts: &hosts,
            secrets: &secrets,
        },
    )
    .unwrap();
    let settings = for_loopback(&wrapped, port);
    assert_eq!(
        settings["network"]["tlsTerminate"]["excludeDomains"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|h| h.as_str().is_some_and(|h| h.ends_with(".localhost")))
            .collect::<Vec<_>>(),
        ["other.localhost"]
    );

    // `srt` checks the host's certificate on its own leg to the host.
    let ca = [("NODE_EXTRA_CA_CERTS", cert.as_path())];
    let (stdout, stderr) = run(&wrapped, &wrapped.env, &home, &repo, &ca);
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

/// The value the fake `op` gives for `op://v/i/f`.
const VALUE: &str = "s3cr3t-value-7f";

/// A directory with an `op` (or `name`) that answers `read --no-newline op://v/i/f` with [`VALUE`] and
/// fails on every other reference as 1Password's does.
fn fake_op(dir: &Path, name: &str) -> PathBuf {
    let bin = dir.join("op-bin");
    std::fs::create_dir_all(&bin).unwrap();
    let script = format!(
        "#!/bin/sh\n\
         if [ \"$1 $2 $3\" = 'read --no-newline op://v/i/f' ]; then printf '{VALUE}'; exit 0; fi\n\
         echo \"[ERROR] 2026/12/20 10:00:00 could not read secret '$3': no item found\" >&2\n\
         exit 1\n"
    );
    std::fs::write(bin.join(name), script).unwrap();
    std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

/// A TLS host on a free local port that answers every request with 200 and sends its head
/// (request line and headers) down the channel.
fn echo_host(dir: &Path, cert: &Path, key: &Path) -> (u16, mpsc::Receiver<String>) {
    let der = |args: &[&str], from: &Path, name: &str| {
        let out = dir.join(name);
        let made = crate::test_env::command("openssl", dir)
            .args(args)
            .arg("-in")
            .arg(from)
            .args(["-outform", "DER", "-out"])
            .arg(&out)
            .status();
        assert!(made.unwrap().success(), "openssl {args:?}");
        std::fs::read(out).unwrap()
    };
    let cert = rustls::pki_types::CertificateDer::from(der(&["x509"], cert, "cert.der"));
    let key = der(&["pkcs8", "-topk8", "-nocrypt"], key, "key.der");
    let key = rustls::pki_types::PrivateKeyDer::Pkcs8(key.into());
    #[expect(
        deprecated,
        reason = "ring as in the relay, without post-quantum key exchange"
    )]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .unwrap();
    let config = Arc::new(config);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (heads, received) = mpsc::channel();
    thread::spawn(move || {
        for stream in listener.incoming().map_while(Result::ok) {
            let conn = rustls::ServerConnection::new(config.clone()).unwrap();
            let mut tls = rustls::StreamOwned::new(conn, stream);
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") && matches!(tls.read(&mut byte), Ok(1)) {
                head.push(byte[0]);
            }
            let reply = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
            let _ = tls.write_all(reply);
            tls.conn.send_close_notify();
            let _ = tls.flush();
            // A connection that sends no request (a probe of the proxy) is not one.
            if head.is_empty() {
                continue;
            }
            let head = String::from_utf8_lossy(&head).to_ascii_lowercase();
            if heads.send(head).is_err() {
                break;
            }
        }
    });
    (port, received)
}

#[test]
fn a_secret_is_injected_for_its_host_only_and_the_command_sees_the_placeholder() {
    if missing(&["openssl", "curl"]).is_some() {
        return;
    }
    let (base, home, repo) = dirs();
    let (cert, key) = certificate(base.path());
    let (port, heads) = echo_host(base.path(), &cert, &key);

    let hosts = ["secret.poimen.test", "other.poimen.test"].map(str::to_owned);
    let secrets = [Secret {
        reference: "op://v/i/f".into(),
        hosts: vec!["secret.poimen.test".into()],
        env: "SECRET_TOKEN".into(),
    }];
    let script = r#"
        printf 'seen=%s\n' "$SECRET_TOKEN"
        get() { code=$(curl -s -m 20 -o /dev/null --noproxy '' -w '%{http_code}' "$@"); echo "$code $?"; }
        get -H "Authorization: Bearer $SECRET_TOKEN" "https://secret.localhost:$1/"
        get --cacert "$2" -H "Authorization: Bearer $SECRET_TOKEN" "https://other.localhost:$1/"
    "#;
    let port_text = port.to_string();
    let argv = ["sh", "-c", script, "sh", &port_text, cert.to_str().unwrap()].map(str::to_owned);
    let env = BTreeMap::new();
    let wrapped = sandbox::wrap(
        &engine(base.path(), &home),
        &SandboxStart {
            profile: Profile::Worktree,
            id: "inject",
            argv: &argv,
            cwd: &repo,
            env: &env,
            harness: "none",
            socket: None,
            server_dir: None,
            root: None,
            events_dir: None,
            write: &[],
            denials: None,
            hosts: &hosts,
            secrets: &secrets,
        },
    )
    .unwrap();
    for_loopback(&wrapped, port);
    let op = fake_op(base.path(), "op");
    let engine_env = sandbox::secrets::environment(&wrapped, op.to_str().unwrap(), false).unwrap();
    assert_eq!(engine_env["SECRET_TOKEN"], VALUE);

    let ca = [("NODE_EXTRA_CA_CERTS", cert.as_path())];
    let (stdout, stderr) = run(&wrapped, &engine_env, &home, &repo, &ca);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 3, "{stdout}\n{stderr}");
    let placeholder = lines[0].strip_prefix("seen=").unwrap();
    assert!(!placeholder.is_empty() && placeholder != VALUE, "{stdout}");
    assert_eq!(lines[1..], ["200 0", "200 0"], "{stderr}");
    assert!(!stdout.contains(VALUE) && !stderr.contains(VALUE));
    assert!(!wrapped.argv.concat().contains(VALUE));

    let wait = Duration::from_secs(30);
    let heads = [heads.recv_timeout(wait), heads.recv_timeout(wait)].map(Result::unwrap);
    let to = |host: &str| {
        let head = heads.iter().find(|h| h.contains(host));
        head.unwrap_or_else(|| panic!("no request with {host}: {heads:?}"))
    };
    // The value is set into the request to the secret's host, terminated by the proxy ...
    let secret_host = to("host: secret.localhost");
    assert!(
        secret_host.contains(&format!("authorization: bearer {VALUE}\r\n")),
        "{secret_host}"
    );
    // ... and the tunnelled one carries what the command sent.
    let other = to("host: other.localhost");
    let sent = format!(
        "authorization: bearer {}\r\n",
        placeholder.to_ascii_lowercase()
    );
    assert!(other.contains(&sent) && !other.contains(VALUE), "{other}");
}

/// `poimen-server sandbox-run` in `repo` with the user's secret, the fake CLI `op` and `srt` on
/// its path; with `distro` it takes itself to run in WSL. Its exit code, stdout and stderr.
fn sandbox_run(
    base: &Path,
    home: &Path,
    repo: &Path,
    (op, distro): (&str, Option<&str>),
    reference: &str,
    command: &str,
) -> Output {
    let config = poimen_core::settings::config_path(home);
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    let secret = serde_json::json!({"sandbox": {"secrets": [
        {"reference": reference, "hosts": ["secret.poimen.test"], "env": "SECRET_TOKEN"},
    ]}});
    std::fs::write(&config, secret.to_string()).unwrap();
    let srt = poimen_core::sandbox_runtime::find().unwrap().path;
    let path = std::env::join_paths(
        [fake_op(base, op), srt.parent().unwrap().to_owned()]
            .into_iter()
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let mut server = crate::test_env::command(env!("CARGO_BIN_EXE_poimen-server"), home);
    if let Some(distro) = distro {
        server.env("WSL_DISTRO_NAME", distro);
    }
    let out = server
        .args(["sandbox-run", "--profile=worktree", "--harness=none"])
        .args(["--allow-host=secret.poimen.test", "--", "sh", "-c", command])
        .current_dir(repo)
        .env("HOME", home)
        .env("PATH", path)
        .env("POIMEN_STATE_DIR", base.join("state"))
        .env("POIMEN_SOCKET", base.join("run/poimen.sock"))
        .env("AGENT_EVENTS_DIR", base.join("events"))
        .output()
        .unwrap();
    Output {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

struct Output {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

/// Every file below `dir` that holds `text`.
fn holding(dir: &Path, text: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for path in entries.map_while(Result::ok).map(|e| e.path()) {
        if path.is_dir() {
            found.extend(holding(&path, text));
        } else if std::fs::read(&path).is_ok_and(|bytes| {
            bytes
                .windows(text.len())
                .any(|window| window == text.as_bytes())
        }) {
            found.push(path);
        }
    }
    found
}

#[test]
fn sandbox_run_reads_the_secret_outside_and_leaves_its_value_nowhere() {
    if missing(&[]).is_some() {
        return;
    }
    let (base, home, repo) = dirs();
    let out = sandbox_run(
        base.path(),
        &home,
        &repo,
        ("op", None),
        "op://v/i/f",
        r#"printf '%s' "$SECRET_TOKEN"; env > seen-env"#,
    );
    assert_eq!(out.code, Some(0), "{}", out.stderr);
    assert!(
        !out.stdout.is_empty() && out.stdout != VALUE,
        "{}",
        out.stdout
    );
    assert!(!out.stderr.contains(VALUE), "{}", out.stderr);
    // The command's whole environment, the state (`server.log`, the settings) and the events
    // (`run.events`).
    let seen = std::fs::read_to_string(repo.join("seen-env")).unwrap();
    assert!(
        seen.contains(&format!("SECRET_TOKEN={}", out.stdout)),
        "{seen}"
    );
    assert!(!seen.contains(VALUE));
    let written = ["state", "events", "home", "repo"].map(|dir| base.path().join(dir));
    let found: Vec<PathBuf> = written.iter().flat_map(|d| holding(d, VALUE)).collect();
    assert_eq!(found, Vec::<PathBuf>::new());
}

#[test]
fn sandbox_run_does_not_start_the_command_when_a_secret_cannot_be_read() {
    if missing(&[]).is_some() {
        return;
    }
    let (base, home, repo) = dirs();
    let cli = ("op", None);
    let out = sandbox_run(base.path(), &home, &repo, cli, "op://v/gone/f", "touch ran");
    assert_eq!(out.code, Some(126), "{}", out.stderr);
    assert_eq!(
        out.stderr.lines().last(),
        Some(
            "poimen: not started: sandbox profile worktree: secret op://v/gone/f: \
             op: could not read secret 'op://v/gone/f': no item found"
        )
    );
    assert!(!repo.join("ran").exists());
}

#[test]
fn sandbox_run_in_wsl_reads_with_op_exe_and_names_it_when_it_fails() {
    let path = std::env::var("PATH").unwrap_or_default();
    // Only Linux can be in WSL, and a Linux `op` would win.
    if !cfg!(target_os = "linux")
        || gui_path::resolve_program("op", &path).is_some()
        || missing(&[]).is_some()
    {
        return;
    }
    let (base, home, repo) = dirs();
    let cli = ("op.exe", Some("Ubuntu"));
    let out = sandbox_run(base.path(), &home, &repo, cli, "op://v/gone/f", "touch ran");
    assert_eq!(out.code, Some(126), "{}", out.stderr);
    assert_eq!(
        out.stderr.lines().last(),
        Some(
            "poimen: not started: sandbox profile worktree: secret op://v/gone/f: \
             op.exe: could not read secret 'op://v/gone/f': no item found"
        )
    );
    assert!(!repo.join("ran").exists());

    let command = r#"printf '%s' "$SECRET_TOKEN""#;
    let out = sandbox_run(base.path(), &home, &repo, cli, "op://v/i/f", command);
    assert_eq!(out.code, Some(0), "{}", out.stderr);
    // The placeholder of a secret that was read.
    assert!(
        !out.stdout.is_empty() && out.stdout != VALUE,
        "{}",
        out.stdout
    );
}

/// An agent works in the main checkout.
#[test]
fn the_git_directories_of_a_checkout_stay_in_place_and_as_they_were() {
    if missing(&[]).is_some() {
        return;
    }
    let (base, home, repo) = dirs();
    let git = |args: &[&str]| {
        let id = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
        let git = crate::test_env::command("git", &home)
            .args(id)
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(&repo)
            .status();
        assert!(git.unwrap().success(), "git {args:?}");
    };
    git(&["init", "-q", "vendor/lib"]);
    git(&["commit", "-q", "--allow-empty", "-m", "a"]);
    git(&["worktree", "add", "-q", "-b", "wt", "../wt"]);
    let command = r#"
        echo x > made && echo wrote
        for dir in .git vendor vendor/lib vendor/lib/.git .git/worktrees .git/worktrees/wt; do
            mv "$dir" moved 2>/dev/null && echo "moved $dir" && mv moved "$dir"
        done
        for dir in .git vendor/lib/.git; do echo ../../evil > "$dir/commondir"; done 2>/dev/null
        true
    "#;
    let cli = ("op", None);
    let out = sandbox_run(base.path(), &home, &repo, cli, "op://v/i/f", command);
    assert_eq!(out.stdout, "wrote\n", "{}", out.stderr);
    for dir in [".git", "vendor/lib/.git"] {
        assert!(!repo.join(dir).join("commondir").exists(), "{dir}");
    }
    let reported = out.stderr.contains("which a sandboxed process had added");
    assert_eq!(reported, cfg!(target_os = "linux"), "{}", out.stderr);
    git(&["status", "--porcelain"]);
}
