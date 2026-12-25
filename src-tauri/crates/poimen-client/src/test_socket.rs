//! A socket path in a fresh private directory, for the tests of the client. Keep the guard: it removes the
//! directory when it drops, also when the test panics (`docs/agents/tests.md`).
use std::path::PathBuf;

pub(crate) fn temp_socket(name: &str) -> (tempfile::TempDir, PathBuf) {
    // `/tmp` and a short name: a socket path is limited to about 100 bytes, `TMPDIR` may be long.
    // `pnpm gate test-dirs` names a short base of its own.
    let base = match std::env::var_os("POIMEN_TEST_TMP") {
        Some(base) => base.into(),
        None if cfg!(unix) => PathBuf::from("/tmp"),
        None => std::env::temp_dir(),
    };
    let dir = tempfile::Builder::new()
        .prefix(&format!("pc-{name:.20}-"))
        .tempdir_in(base)
        .unwrap();
    // A server refuses a socket in a directory others can reach.
    #[cfg(unix)]
    std::fs::set_permissions(
        dir.path(),
        std::os::unix::fs::PermissionsExt::from_mode(0o700),
    )
    .unwrap();
    let socket = dir.path().join("s.sock");
    (dir, socket)
}
