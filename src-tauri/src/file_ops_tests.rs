use super::*;
use crate::test_dir::TestDir;
use poimen_core::snapshot::Space;

/// A repository `space` with a folder and two files, and a directory `outside` beside it.
fn fixture(name: &str) -> (TestDir, PathBuf, PathBuf) {
    let dir = TestDir::new(&format!("poimen-file-ops-{name}-"));
    let (space, outside) = (dir.join("space"), dir.join("outside"));
    for d in [&space.join("src"), &space.join(".git"), &outside] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(space.join("a.txt"), "a").unwrap();
    std::fs::write(space.join("src/b.txt"), "b").unwrap();
    std::fs::write(space.join(".git/HEAD"), "ref").unwrap();
    std::fs::write(outside.join("secret.txt"), "secret").unwrap();
    (dir, space, outside)
}

fn snapshot(dirs: &[&Path]) -> Snapshot {
    Snapshot {
        spaces: dirs
            .iter()
            .enumerate()
            .map(|(i, dir)| Space {
                space_id: format!("s{i}"),
                cwd: Some(dir.to_string_lossy().into_owned()),
                ..Space::default()
            })
            .collect(),
        ..Snapshot::default()
    }
}

fn scope(space: &Path) -> Scope {
    Scope::of(&space.to_string_lossy(), &snapshot(&[space])).unwrap()
}

fn read(path: PathBuf) -> String {
    std::fs::read_to_string(path).unwrap()
}

/// A trash that removes the entry and reports what it got.
fn trashed(scope: &Scope, path: &str) -> Result<PathBuf, String> {
    let mut got = None;
    remove(scope, path, |p| {
        got = Some(p.to_path_buf());
        Ok(())
    })?;
    Ok(got.expect("the trash was called"))
}

#[test]
fn creates_files_and_folders() {
    let (_dir, space, _) = fixture("create");
    let s = scope(&space);
    create(&s, "src/new.rs", NewKind::File).unwrap();
    create(&s, "docs", NewKind::Dir).unwrap();
    assert_eq!(read(space.join("src/new.rs")), "");
    assert!(space.join("docs").is_dir());
}

#[test]
fn renames_a_file_and_a_folder_and_keeps_their_content() {
    let (_dir, space, _) = fixture("rename");
    let s = scope(&space);
    rename(&s, "a.txt", "c.txt").unwrap();
    rename(&s, "src", "lib").unwrap();
    assert_eq!(read(space.join("c.txt")), "a");
    assert_eq!(read(space.join("lib/b.txt")), "b");
    assert!(!space.join("a.txt").exists());
    // The name it has already is no clash, and a change of case alone works.
    rename(&s, "c.txt", "c.txt").unwrap();
    rename(&s, "c.txt", "C.txt").unwrap();
    assert_eq!(read(space.join("C.txt")), "a");
}

#[test]
fn a_name_clash_replaces_nothing() {
    let (_dir, space, _) = fixture("clash");
    let s = scope(&space);
    std::fs::write(space.join("c.txt"), "c").unwrap();
    std::fs::create_dir(space.join("empty")).unwrap();
    for (path, kind) in [
        ("a.txt", NewKind::File),
        ("a.txt", NewKind::Dir),
        ("src", NewKind::File),
        ("src", NewKind::Dir),
    ] {
        assert_eq!(create(&s, path, kind), Err(EXISTS.into()), "{path}");
    }
    assert_eq!(rename(&s, "a.txt", "c.txt"), Err(EXISTS.into()));
    assert_eq!(rename(&s, "a.txt", "src"), Err(EXISTS.into()));
    // `rename` of the system would replace an empty folder.
    assert_eq!(rename(&s, "src", "empty"), Err(EXISTS.into()));
    assert_eq!(read(space.join("a.txt")), "a");
    assert_eq!(read(space.join("c.txt")), "c");
    assert_eq!(read(space.join("src/b.txt")), "b");
}

#[test]
fn paths_outside_the_space_are_refused() {
    let (_dir, space, outside) = fixture("outside");
    let s = scope(&space);
    let absolute = outside.join("secret.txt").to_string_lossy().into_owned();
    for path in [
        "../outside/secret.txt",
        "src/../../outside/x",
        &absolute,
        "",
        ".",
    ] {
        assert!(create(&s, path, NewKind::File).is_err(), "{path}");
        assert!(rename(&s, path, "x").is_err(), "{path}");
        assert_eq!(trashed(&s, path), Err(OUTSIDE.into()), "{path}");
    }
    assert_eq!(read(outside.join("secret.txt")), "secret");
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 1);
}

#[test]
fn a_new_name_is_never_a_path() {
    let (_dir, space, outside) = fixture("names");
    let s = scope(&space);
    for name in ["", "  ", ".", "..", "../x", "src/x", "a\\b", "a\0b"] {
        assert!(rename(&s, "a.txt", name).is_err(), "{name:?}");
    }
    assert!(create(&s, "src/", NewKind::File).is_err());
    assert!(create(&s, "src/..", NewKind::Dir).is_err());
    assert_eq!(read(space.join("a.txt")), "a");
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 1);
}

#[test]
fn the_git_directory_is_never_changed() {
    let (_dir, space, _) = fixture("git");
    let s = scope(&space);
    assert_eq!(trashed(&s, ".git"), Err(GIT.into()));
    assert_eq!(trashed(&s, ".GIT/HEAD"), Err(GIT.into()));
    assert_eq!(create(&s, ".git/x", NewKind::File), Err(GIT.into()));
    assert_eq!(rename(&s, "a.txt", ".git"), Err(GIT.into()));
    assert_eq!(read(space.join(".git/HEAD")), "ref");
}

#[test]
fn a_root_that_is_no_space_or_pane_is_refused() {
    let (_dir, space, outside) = fixture("root");
    assert!(Scope::of(&outside.to_string_lossy(), &snapshot(&[&space])).is_err());
}

/// The root of a pane may be larger than the space: only what the space holds may change.
#[test]
fn a_pane_root_outside_every_space_is_read_only() {
    let (_dir, space, _) = fixture("pane-root");
    let terminal = poimen_core::snapshot::Terminal {
        cwd: Some(space.to_string_lossy().into_owned()),
        ..Default::default()
    };
    let mut snapshot = snapshot(&[&space.join("src")]);
    snapshot.terminals.push(terminal);
    let s = Scope::of(&space.to_string_lossy(), &snapshot).unwrap();
    assert_eq!(trashed(&s, "a.txt"), Err(OUTSIDE.into()));
    // The folder of the space itself is not inside it.
    assert_eq!(trashed(&s, "src"), Err(OUTSIDE.into()));
    assert_eq!(trashed(&s, "src/b.txt"), Ok(space.join("src/b.txt")));
}

#[test]
fn removing_hands_the_entry_to_the_trash_and_reports_its_failure() {
    let (_dir, space, _) = fixture("trash");
    let s = scope(&space);
    assert_eq!(trashed(&s, "src/b.txt"), Ok(space.join("src/b.txt")));
    assert_eq!(trashed(&s, "src"), Ok(space.join("src")));
    assert_eq!(
        trashed(&s, "gone.txt"),
        Err("The file or folder does not exist".into())
    );
    assert_eq!(
        remove(&s, "a.txt", |_| Err("no trash".into())),
        Err("no trash".into())
    );
    assert_eq!(read(space.join("a.txt")), "a");
}

#[cfg(unix)]
#[test]
fn symlinks_out_of_the_space_are_refused() {
    use std::os::unix::fs::symlink;
    let (_dir, space, outside) = fixture("symlink");
    symlink(&outside, space.join("out")).unwrap();
    symlink(outside.join("secret.txt"), space.join("secret")).unwrap();
    symlink(outside.join("missing"), space.join("dangling")).unwrap();
    let s = scope(&space);
    // Through a linked folder.
    assert_eq!(create(&s, "out/x", NewKind::File), Err(OUTSIDE.into()));
    assert_eq!(rename(&s, "out/secret.txt", "x"), Err(OUTSIDE.into()));
    assert_eq!(trashed(&s, "out/secret.txt"), Err(OUTSIDE.into()));
    // The links themselves.
    for link in ["out", "secret", "dangling"] {
        assert!(rename(&s, link, "x").is_err(), "{link}");
        assert!(trashed(&s, link).is_err(), "{link}");
    }
    // Creating over a link never writes through it.
    assert_eq!(create(&s, "dangling", NewKind::File), Err(EXISTS.into()));
    assert!(!outside.join("missing").exists());
    assert_eq!(read(outside.join("secret.txt")), "secret");
}

#[cfg(unix)]
#[test]
fn a_symlink_inside_the_space_is_changed_itself() {
    use std::os::unix::fs::symlink;
    let (_dir, space, _) = fixture("link-inside");
    symlink(space.join("a.txt"), space.join("alias")).unwrap();
    symlink(space.join(".git"), space.join("history")).unwrap();
    let s = scope(&space);
    assert_eq!(trashed(&s, "alias"), Ok(space.join("alias")));
    rename(&s, "alias", "other").unwrap();
    assert!(space.join("other").is_symlink());
    assert_eq!(read(space.join("a.txt")), "a");
    assert_eq!(trashed(&s, "history/HEAD"), Err(GIT.into()));
}
