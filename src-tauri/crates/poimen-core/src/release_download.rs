//! Download a public asset of a poimen release and check it against `SHA256SUMS`: the server
//! archives the app installs on a machine and the `srt` of the sandbox
//! ([`crate::sandbox_runtime`]).

use std::process::Stdio;

use sha2::{Digest, Sha256};

use crate::gui_path;

/// The repository whose releases carry the assets.
pub const RELEASES: &str = "https://github.com/GravionLabs/poimen/releases/download";

/// A bound on a downloaded asset (`srt`, the largest, is about 50 MB).
const MAX_DOWNLOAD: usize = 128 * 1024 * 1024;

/// Downloads a public release asset.
pub trait Fetch: Send + Sync {
    fn get(&self, url: &str) -> Result<Vec<u8>, String>;
}

/// `curl` from the login-shell `PATH`: https only, redirects followed, no credential.
pub struct Curl;

impl Fetch for Curl {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        BoundedCurl {
            max_seconds: 300,
            max_bytes: MAX_DOWNLOAD,
        }
        .get(url)
    }
}

/// [`Curl`] with bounds of its own, for a request that is not an asset.
pub struct BoundedCurl {
    pub max_seconds: u32,
    pub max_bytes: usize,
}

impl Fetch for BoundedCurl {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        let path = gui_path::absolute_entries(&gui_path::child_path());
        let program = gui_path::resolve_program("curl", &path).ok_or("curl is not on the PATH")?;
        let out = gui_path::command(&program)
            .args([
                "--fail",
                "--silent",
                "--show-error",
                "--location",
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--max-time",
                &self.max_seconds.to_string(),
                "--max-filesize",
                &self.max_bytes.to_string(),
                "--",
                url,
            ])
            .env("PATH", &path)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            let why = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            return Err(format!("download of {url} failed: {why}"));
        }
        Ok(out.stdout)
    }
}

/// The hex digest of `name` in the text of a `SHA256SUMS` file (`<hex>  <name>`, `*` allowed).
pub fn expected_sum(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.trim().split_once(char::is_whitespace)?;
        let file = file.trim().trim_start_matches('*');
        (file == name && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    })
}

/// `bytes` in lowercase hex.
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// The SHA-256 of `bytes`, as `SHA256SUMS` writes it.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}
