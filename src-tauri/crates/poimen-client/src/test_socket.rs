//! A socket path in a fresh private directory, for the tests of the client. Keep the guard: it removes the
//! directory when it drops, also when the test panics (`docs/agents/tests.md`).
use std::path::PathBuf;

/// The environment of the processes the tests below start.
#[cfg(all(test, unix))]
#[path = "../../../test-support/test_env.rs"]
mod test_env;
#[path = "../../../test-support/test_tmpdir.rs"]
pub(crate) mod test_tmpdir;

pub(crate) fn temp_socket(name: &str) -> (tempfile::TempDir, PathBuf) {
    // A short name: a socket path is limited to about 100 bytes.
    let dir = tempfile::Builder::new()
        .prefix(&format!("pc-{name:.20}-"))
        .tempdir_in(test_tmpdir::base())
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

/// The choice of `test-support/test_tmpdir.rs`, tested here once for all the helpers that use it.
#[cfg(all(test, unix))]
mod tests {
    use std::ffi::OsStr;
    use std::os::unix::fs::symlink;
    use std::path::Path;

    use super::*;

    /// A directory below `/tmp`, so short, whose resolved path has `len` bytes in all.
    fn dir_of(len: usize) -> (tempfile::TempDir, PathBuf) {
        // Resolved: `/tmp` is a link on macOS.
        let base = tempfile::Builder::new()
            .prefix("tt-")
            .tempdir_in(Path::new("/tmp").canonicalize().unwrap())
            .unwrap();
        let rest = len - base.path().as_os_str().len() - 1;
        let dir = base.path().join("d".repeat(rest));
        std::fs::create_dir(&dir).unwrap();
        (base, dir)
    }

    fn refusal(value: impl AsRef<OsStr>) -> String {
        test_tmpdir::choose(Some(value.as_ref())).unwrap_err()
    }

    #[test]
    fn without_a_value_the_directory_is_tmp() {
        assert_eq!(test_tmpdir::choose(None), Ok("/tmp".into()));
        assert_eq!(test_tmpdir::choose(Some(OsStr::new(""))), Ok("/tmp".into()));
    }

    #[test]
    fn an_existing_absolute_directory_of_40_bytes_is_taken() {
        let (_base, dir) = dir_of(40);
        assert_eq!(test_tmpdir::choose(Some(dir.as_os_str())), Ok(dir));
    }

    #[test]
    fn a_directory_that_cannot_be_used_names_the_variable_and_the_limit() {
        let rule = "it names an existing directory by an absolute path of at most 40 bytes, \
                    so that a socket path below it stays under the limit of 103 bytes";
        let (base, long) = dir_of(41);
        let file = base.path().join("f");
        std::fs::write(&file, b"").unwrap();
        let link = base.path().join("l");
        symlink(&long, &link).unwrap();
        for (value, what) in [
            (Path::new("relative/dir"), "is not absolute"),
            (Path::new("/tmp/tt-no-such-directory"), "does not exist"),
            (&file, "is not a directory"),
            (&long, "is too long"),
            // Short itself, too long once resolved.
            (&link, "is too long"),
        ] {
            let expected = format!("TEST_TMPDIR={} {what}: {rule}", value.display());
            assert_eq!(refusal(value), expected);
        }
    }

    fn run_again(name: &str, value: impl AsRef<OsStr>) -> (bool, String) {
        let command = super::test_env::probe(std::env::current_exe().unwrap());
        let out = test_tmpdir::rerun(command, module_path!(), name, value);
        let said = [out.stdout, out.stderr].concat();
        (out.status.success(), String::from_utf8(said).unwrap())
    }

    #[test]
    fn a_socket_lies_in_test_tmpdir() {
        if test_tmpdir::is_rerun() {
            let (_dir, socket) = temp_socket("base");
            println!("made at {}", socket.display());
            return;
        }
        let (_base, dir) = dir_of(30);
        let (passed, said) = run_again("a_socket_lies_in_test_tmpdir", &dir);
        let expected = format!("made at {}/pc-base-", dir.display());
        assert!(passed && said.contains(&expected), "{said}");
    }

    #[test]
    fn a_refused_directory_ends_the_test_with_the_reason() {
        if test_tmpdir::is_rerun() {
            temp_socket("refused");
            return;
        }
        let (passed, said) = run_again("a_refused_directory_ends_the_test_with_the_reason", "x");
        assert!(!passed, "{said}");
        assert!(said.contains("TEST_TMPDIR=x is not absolute"), "{said}");
    }
}
