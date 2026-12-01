use super::*;
use crate::file_preview::{Preview, read, watch_outside};
use crate::test_dir::TestDir;
use std::sync::mpsc;
use std::time::Duration;

/// A space directory `space` with the file `a.txt` holding `content`.
fn space(name: &str, content: &[u8]) -> (TestDir, PathBuf, String) {
    let dir = TestDir::new(&format!("poimen-write-{name}-"));
    let space = dir.join("space");
    std::fs::create_dir(&space).unwrap();
    let file = space.join("a.txt");
    std::fs::write(&file, content).unwrap();
    let path = file.to_string_lossy().into_owned();
    (dir, space, path)
}

fn save(path: &str, text: &str, expected: Option<&str>, root: &Path) -> Result<Written, String> {
    write(
        path,
        text,
        expected,
        &[root.to_path_buf()],
        &OwnWrites::default(),
    )
}

fn content(path: &str) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn a_file_with_the_loaded_hash_is_written_and_its_new_hash_returned() {
    let (_dir, space, path) = space("save", b"one\n");
    let Ok(Preview::Text { hash, .. }) = read(&path) else {
        panic!("not a text file");
    };
    let saved = save(&path, "two\n", Some(&hash), &space).unwrap();
    assert_eq!(content(&path), "two\n");
    assert_eq!(
        saved,
        Written::Saved {
            hash: content_hash(b"two\n")
        }
    );
    // Nothing but the file is left beside it.
    assert_eq!(std::fs::read_dir(&space).unwrap().count(), 1);
}

#[test]
fn a_changed_file_is_a_conflict_and_stays() {
    let (_dir, space, path) = space("conflict", b"theirs\n");
    let loaded = content_hash(b"one\n");
    assert_eq!(
        save(&path, "mine\n", Some(&loaded), &space),
        Ok(Written::Conflict)
    );
    assert_eq!(content(&path), "theirs\n");
    // A file where none was expected.
    assert_eq!(save(&path, "mine\n", None, &space), Ok(Written::Conflict));
}

#[test]
fn a_deleted_file_is_only_created_again_when_none_is_expected() {
    let (_dir, space, path) = space("deleted", b"one\n");
    std::fs::remove_file(&path).unwrap();
    let loaded = content_hash(b"one\n");
    assert_eq!(
        save(&path, "mine\n", Some(&loaded), &space),
        Ok(Written::Conflict)
    );
    assert!(!Path::new(&path).exists());
    assert!(matches!(
        save(&path, "mine\n", None, &space),
        Ok(Written::Saved { .. })
    ));
    assert_eq!(content(&path), "mine\n");
}

#[test]
fn a_file_whose_directory_is_gone_is_a_conflict() {
    let (_dir, space, _) = space("no-dir", b"one\n");
    let path = space.join("gone/a.txt").to_string_lossy().into_owned();
    assert_eq!(
        save(&path, "x", Some("hash"), &space),
        Ok(Written::Conflict)
    );
    assert!(save(&path, "x", None, &space).is_err());
}

#[test]
fn a_path_outside_the_open_spaces_is_refused() {
    let (dir, space, _) = space("outside", b"one\n");
    let outside = dir.join("outside.txt");
    std::fs::write(&outside, "one\n").unwrap();
    let hash = content_hash(b"one\n");
    for path in [outside.clone(), space.join("../outside.txt")] {
        let path = path.to_string_lossy().into_owned();
        assert_eq!(
            save(&path, "mine\n", Some(&hash), &space),
            Err(OUTSIDE.into())
        );
    }
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "one\n");
    // Without an open space nothing is written.
    let path = space.join("a.txt").to_string_lossy().into_owned();
    assert_eq!(
        write(&path, "x", Some(&hash), &[], &OwnWrites::default()),
        Err(OUTSIDE.into())
    );
}

#[test]
fn a_relative_path_is_refused() {
    let (_dir, space, _) = space("relative", b"one\n");
    assert!(save("a.txt", "x", None, &space).is_err());
}

#[cfg(unix)]
#[test]
fn a_symlink_out_of_the_spaces_is_refused() {
    use std::os::unix::fs::symlink;
    let (dir, space, _) = space("link-out", b"one\n");
    let secret = dir.join("secret");
    std::fs::create_dir(&secret).unwrap();
    std::fs::write(secret.join("key"), "one\n").unwrap();
    symlink(secret.join("key"), space.join("file-link")).unwrap();
    symlink(&secret, space.join("dir-link")).unwrap();
    symlink(dir.join("nowhere"), space.join("dangling")).unwrap();
    let hash = content_hash(b"one\n");
    for (name, expected) in [
        ("file-link", Some(hash.as_str())),
        ("dir-link/key", Some(hash.as_str())),
        ("dir-link/new", None),
        ("dangling", None),
    ] {
        let path = space.join(name).to_string_lossy().into_owned();
        assert!(save(&path, "mine\n", expected, &space).is_err(), "{name}");
    }
    assert_eq!(
        std::fs::read_to_string(secret.join("key")).unwrap(),
        "one\n"
    );
    assert!(!secret.join("new").exists());
}

#[cfg(unix)]
#[test]
fn a_symlink_inside_a_space_writes_its_target_and_stays_a_link() {
    let (_dir, space, path) = space("link-in", b"one\n");
    let link = space.join("link");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    let hash = content_hash(b"one\n");
    save(&link.to_string_lossy(), "two\n", Some(&hash), &space).unwrap();
    assert!(link.symlink_metadata().unwrap().is_symlink());
    assert_eq!(content(&path), "two\n");
}

#[cfg(unix)]
#[test]
fn the_permissions_are_kept_and_a_read_only_file_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, space, path) = space("mode", b"one\n");
    let mode = |m| std::fs::set_permissions(&path, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o751);
    save(&path, "two\n", Some(&content_hash(b"one\n")), &space).unwrap();
    let meta = std::fs::metadata(&path).unwrap();
    assert_eq!(meta.permissions().mode() & 0o777, 0o751);
    mode(0o444);
    assert!(save(&path, "x", Some(&content_hash(b"two\n")), &space).is_err());
    assert_eq!(content(&path), "two\n");
}

#[test]
fn binary_and_too_large_files_are_refused() {
    for (name, old) in [
        ("nul", b"a\0b".to_vec()),
        ("utf8", vec![0xff, 0xfe, 0x41]),
        ("large", vec![b'a'; MAX_BYTES as usize + 1]),
    ] {
        let (_dir, space, path) = space(name, &old);
        let hash = content_hash(&old);
        assert!(save(&path, "x", Some(&hash), &space).is_err(), "{name}");
        assert_eq!(std::fs::read(&path).unwrap(), old, "{name}");
    }
}

#[test]
fn a_binary_or_too_large_new_text_is_refused() {
    let (_dir, space, path) = space("new-text", b"one\n");
    let hash = content_hash(b"one\n");
    let large = "a".repeat(MAX_BYTES as usize + 1);
    assert!(save(&path, "a\0b", Some(&hash), &space).is_err());
    assert!(save(&path, &large, Some(&hash), &space).is_err());
    assert_eq!(content(&path), "one\n");
}

#[test]
fn line_endings_and_the_final_newline_of_the_file_are_kept() {
    for (old, new, expected) in [
        ("a\r\nb\r\n", "a\nc\n", "a\r\nc\r\n"),
        ("a\r\nb\r\n", "a\nc", "a\r\nc\r\n"),
        ("a\r\nb", "a\nc\n", "a\r\nc"),
        ("a\nb\n", "a\r\nc\r\n", "a\nc\n"),
        ("a\nb\n", "a\nc", "a\nc\n"),
        ("a\nb", "a\nc\n\n", "a\nc"),
        ("a\rb\r", "a\nc\n", "a\rc\r"),
        // Most lines decide.
        ("a\r\nb\r\nc\n", "x\ny\n", "x\r\ny\r\n"),
        ("a\nb\n", "", ""),
        ("", "a\n", "a\n"),
        ("", "a", "a"),
    ] {
        let (_dir, space, path) = space("eol", old.as_bytes());
        let hash = content_hash(old.as_bytes());
        save(&path, new, Some(&hash), &space).unwrap();
        assert_eq!(content(&path), expected, "{old:?} <- {new:?}");
    }
}

#[test]
fn the_watch_reports_a_change_from_outside_but_not_the_apps_own_write() {
    let (_dir, space, path) = space("watch", b"one\n");
    let own = OwnWrites::default();
    let (tx, rx) = mpsc::channel();
    let _handle = watch_outside(PathBuf::from(&path), own.clone(), move || {
        let _ = tx.send(());
    })
    .expect("watch");
    write(
        &path,
        "two\n",
        Some(&content_hash(b"one\n")),
        std::slice::from_ref(&space),
        &own,
    )
    .unwrap();
    assert!(rx.recv_timeout(Duration::from_millis(500)).is_err());
    std::fs::write(&path, "theirs\n").unwrap();
    rx.recv_timeout(Duration::from_secs(10))
        .expect("a change from outside");
    // Back to the app's text from outside: reported too.
    std::fs::write(&path, "two\n").unwrap();
    rx.recv_timeout(Duration::from_secs(10))
        .expect("a change back");
}

#[test]
fn the_wire_shape_is_tagged_by_state() {
    assert_eq!(
        serde_json::to_value(Written::Conflict).unwrap(),
        serde_json::json!({ "state": "conflict" })
    );
    assert_eq!(
        serde_json::to_value(Written::Saved { hash: "h".into() }).unwrap(),
        serde_json::json!({ "state": "saved", "hash": "h" })
    );
}
