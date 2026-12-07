//! `file.write` (#1013): a file of a client in the server's cache directory.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use poimen_client::protocol::{ErrorCode, encode_bytes};
use poimen_client::{Client, ClientError};
use poimen_server::{Config, PtyHost, Server};
use serde_json::{Value, json};

const HOUR_MS: u64 = 60 * 60 * 1000;

struct Env {
    client: Client,
    /// The server's cache directory.
    files: PathBuf,
    /// Milliseconds the server's clock is ahead.
    ahead: Arc<AtomicU64>,
    sweep: Box<dyn Fn()>,
    dir: ServerDir,
}

impl Env {
    fn new() -> Self {
        let dir = ServerDir::new("poimen-file-write-");
        let config = Config {
            socket: dir.join("run").join("server.sock"),
            state_file: dir.join("state").join("server.json"),
            history_dir: dir.join("state").join("history"),
            scrollback: 100,
            home: None,
            pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
        };
        let server = Server::bind(config.clone()).expect("bind");
        let ahead = Arc::new(AtomicU64::new(0));
        let clock = Arc::clone(&ahead);
        server.set_clock(move || {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
            now.as_millis() as u64 + clock.load(Ordering::SeqCst)
        });
        let sweep = Box::new(server.file_sweeper());
        dir.serve(server);
        Self {
            client: Client::new(&config.socket),
            files: dir.join("state").join("files"),
            ahead,
            sweep,
            dir,
        }
    }

    fn write(&self, name: &str, bytes: &[u8]) -> Result<String, ClientError> {
        self.client.write_file(name, bytes.to_vec(), &mut |_| {})
    }

    fn uploads(&self) -> usize {
        std::fs::read_dir(&self.files).map_or(0, |d| d.count())
    }

    fn refused(&self, params: Value) -> ErrorCode {
        match self.client.request("file.write", params) {
            Err(ClientError::Server { code, .. }) => code,
            other => panic!("expected a refusal, got {other:?}"),
        }
    }
}

fn chunk(name: &str, size: u64, offset: u64, data: &[u8]) -> Value {
    json!({"name": name, "size": size, "offset": offset, "data": encode_bytes(data)})
}

#[test]
fn writes_a_file_in_chunks_into_the_cache_directory() {
    let env = Env::new();
    let bytes: Vec<u8> = (0..600 * 1024u32).map(|i| (i % 251) as u8).collect();
    let mut seen = Vec::new();
    let path = env
        .client
        .write_file("a b's.png", bytes.clone(), &mut |n| seen.push(n))
        .unwrap();
    let path = Path::new(&path);
    assert_eq!(path.file_name().unwrap(), "a b's.png");
    assert_eq!(path.parent().unwrap().parent().unwrap(), env.files);
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    assert_eq!(seen, [256 * 1024, 512 * 1024, 600 * 1024]);
    // The same name again never overwrites.
    let second = env.write("a b's.png", b"two").unwrap();
    assert_ne!(Path::new(&second), path);
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}

#[cfg(unix)]
#[test]
fn the_file_and_its_directories_are_the_users_alone() {
    use std::os::unix::fs::PermissionsExt;
    let env = Env::new();
    let path = PathBuf::from(env.write("a.png", b"x").unwrap());
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&path), 0o600);
    assert_eq!(mode(path.parent().unwrap()), 0o700);
    assert_eq!(mode(&env.files), 0o700);
}

#[test]
fn refuses_a_file_over_the_limit_or_empty() {
    let env = Env::new();
    let over = 20 * 1024 * 1024 + 1;
    assert_eq!(
        env.refused(chunk("a.png", over, 0, b"x")),
        ErrorCode::InvalidParams
    );
    assert_eq!(
        env.refused(chunk("a.png", 0, 0, b"")),
        ErrorCode::InvalidParams
    );
    // More bytes than the announced size.
    assert_eq!(
        env.refused(chunk("a.png", 2, 0, b"abc")),
        ErrorCode::InvalidParams
    );
    assert_eq!(env.uploads(), 0);
}

#[test]
fn refuses_a_name_that_is_not_a_bare_file_name() {
    let env = Env::new();
    for name in [
        "../x.png", "/etc/x", "a/b", "a\\b", "..", ".", "", "a\nb", "a\u{1b}b", "a\0b",
    ] {
        let code = env.refused(chunk(name, 1, 0, b"x"));
        assert_eq!(code, ErrorCode::InvalidParams, "{name:?}");
    }
    assert_eq!(env.uploads(), 0);
    assert!(!env.dir.join("state").join("x.png").exists());
}

#[test]
fn a_later_chunk_needs_the_servers_upload_id_and_offset() {
    let env = Env::new();
    let first = env
        .client
        .request("file.write", chunk("a.png", 6, 0, b"abc"))
        .unwrap();
    assert_eq!(first["received"], 3);
    assert_eq!(first.get("path"), None);
    let with = |upload: &Value, offset: u64| {
        let mut params = chunk("a.png", 6, offset, b"def");
        params["upload"] = upload.clone();
        params
    };
    let id = &first["upload"];
    assert_eq!(env.refused(with(id, 0)), ErrorCode::Conflict);
    let outside = json!("../../state");
    assert_eq!(env.refused(with(&outside, 3)), ErrorCode::InvalidParams);
    assert_eq!(env.refused(with(&json!("f9-00"), 3)), ErrorCode::NotFound);
    let done = env.client.request("file.write", with(id, 3)).unwrap();
    let path = done["path"].as_str().unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"abcdef");
}

#[test]
fn removes_the_files_after_24_hours() {
    let env = Env::new();
    let old = env.write("old.png", b"x").unwrap();
    env.ahead.store(23 * HOUR_MS, Ordering::SeqCst);
    (env.sweep)();
    assert!(Path::new(&old).exists());
    env.ahead.store(25 * HOUR_MS, Ordering::SeqCst);
    (env.sweep)();
    assert!(!Path::new(&old).exists());
    assert_eq!(env.uploads(), 0);
}
