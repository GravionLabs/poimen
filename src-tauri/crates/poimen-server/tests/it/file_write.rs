//! `file.write` (#1013): a file of a client in the server's cache directory.

use crate::server_dir::ServerDir;

use std::path::{Path, PathBuf};

use poimen_client::protocol::{ErrorCode, encode_bytes};
use poimen_client::{Client, ClientError};
use poimen_server::{Config, Server};
use serde_json::{Value, json};

struct Env {
    client: Client,
    /// The server's cache directory.
    files: PathBuf,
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
            pty_host: crate::server_dir::pty_host(&dir),
        };
        let server = Server::bind(config.clone()).expect("bind");
        dir.serve(server);
        Self {
            client: Client::new(&config.socket),
            files: dir.join("state").join("files"),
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
fn refuses_a_name_with_a_path_separator() {
    let env = Env::new();
    let code = env.refused(chunk("../x.png", 1, 0, b"x"));
    assert_eq!(code, ErrorCode::InvalidParams);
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
