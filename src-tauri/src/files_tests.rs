use super::*;
use crate::file_preview::{Msg, coalesce};
use crate::test_dir::TestDir;
use poimen_core::snapshot::Space;
use std::sync::mpsc;

fn temp(name: &str) -> TestDir {
    TestDir::new(&format!("poimen-files-{name}-"))
}

fn touch(root: &Path, files: &[&str]) {
    for file in files {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "x").unwrap();
    }
}

/// A repository with ignore rules in its root, in a subdirectory and in `.git/info/exclude`.
fn repo(name: &str) -> TestDir {
    let dir = temp(name);
    touch(
        &dir,
        &[
            ".git/HEAD",
            ".env",
            ".github/ci.yml",
            "README.md",
            "build/out/app.js",
            "debug.log",
            "local.txt",
            "src/Main.rs",
            "src/gen/types.rs",
            "src/trace.log",
        ],
    );
    std::fs::create_dir_all(dir.join(".git/info")).unwrap();
    std::fs::write(dir.join(".git/info/exclude"), "local.txt\n").unwrap();
    std::fs::write(dir.join(".gitignore"), "build/\n*.log\n").unwrap();
    std::fs::write(dir.join("src/.gitignore"), "gen/\n").unwrap();
    dir
}

/// The entries as `name`, `name/` for a directory and `name@` for a symlink; ignored ones start
/// with `!`.
fn names(root: &Path, dir: &str, hidden: bool) -> Vec<String> {
    list(root, dir, hidden)
        .unwrap()
        .into_iter()
        .map(|e| {
            let mark = if e.ignored { "!" } else { "" };
            let kind = match e.kind {
                Kind::Dir => "/",
                Kind::File => "",
                Kind::Symlink => "@",
            };
            format!("{mark}{}{kind}", e.name)
        })
        .collect()
}

#[test]
fn directories_come_first_and_the_ignore_rules_flag_entries() {
    let root = repo("ignore");
    assert_eq!(
        names(&root, "", false),
        ["!build/", "src/", "!debug.log", "!local.txt", "README.md"].map(|n| n.to_owned())
    );
    assert_eq!(
        names(&root, "src", false),
        ["!gen/", "Main.rs", "!trace.log"]
    );
    // An absolute path below the root is the same directory.
    let src = root.join("src");
    assert_eq!(
        names(&root, src.to_str().unwrap(), false),
        names(&root, "src", false)
    );
}

#[test]
fn everything_below_an_ignored_directory_is_ignored() {
    let root = repo("below");
    assert_eq!(names(&root, "build", false), ["!out/"]);
    assert_eq!(names(&root, "build/out", false), ["!app.js"]);
    assert_eq!(names(&root, "src/gen", false), ["!types.rs"]);
}

#[test]
fn dot_files_show_only_with_hidden_and_git_never() {
    let root = repo("hidden");
    assert_eq!(
        names(&root, "", true),
        [
            ".github/",
            "!build/",
            "src/",
            ".env",
            ".gitignore",
            "!debug.log",
            "!local.txt",
            "README.md"
        ]
    );
    assert!(list(&root, ".git", true).is_err());
    assert!(list(&root, ".git/info", true).is_err());
}

#[test]
fn a_path_outside_the_root_is_refused() {
    let dir = temp("outside");
    touch(&dir, &["root/a.txt", "other/b.txt"]);
    let root = dir.join("root");
    for path in ["..", "../other", dir.join("other").to_str().unwrap()] {
        assert_eq!(list(&root, path, true), Err(OUTSIDE.into()), "{path}");
    }
    assert_eq!(
        list(&root, "none", true),
        Err("The directory does not exist".into())
    );
    assert_eq!(list(&root, "a.txt", true), Err("Not a directory".into()));
}

#[cfg(unix)]
#[test]
fn a_symlink_out_of_the_root_is_listed_but_not_followed() {
    use std::os::unix::fs::symlink;
    let dir = temp("symlink");
    touch(&dir, &["root/sub/a.txt", "other/secret.txt"]);
    let root = dir.join("root");
    symlink(dir.join("other"), root.join("out")).unwrap();
    symlink(dir.join("other/secret.txt"), root.join("secret.txt")).unwrap();
    symlink(root.join("sub"), root.join("in")).unwrap();
    assert_eq!(
        names(&root, "", false),
        ["sub/", "in@", "out@", "secret.txt@"]
    );
    assert_eq!(list(&root, "out", false), Err(OUTSIDE.into()));
    assert_eq!(names(&root, "in", false), ["a.txt"]);
    assert_eq!(search(&root, "", 10), ["sub/a.txt"]);
}

fn snapshot(space: Option<&Path>, foreground: Option<&Path>, cwd: Option<&Path>) -> Snapshot {
    let text = |p: Option<&Path>| p.map(|p| p.to_string_lossy().into_owned());
    Snapshot {
        spaces: vec![Space {
            cwd: text(space),
            ..Space::default()
        }],
        terminals: vec![Terminal {
            cwd: text(cwd),
            foreground_cwd: text(foreground),
            ..Terminal::default()
        }],
        ..Snapshot::default()
    }
}

#[test]
fn a_verbatim_windows_path_loses_its_prefix() {
    assert_eq!(plain(r"\\?\C:\work\a"), r"C:\work\a");
    assert_eq!(plain(r"\\?\UNC\host\share"), r"\\host\share");
    assert_eq!(plain("/work/a"), "/work/a");
}

#[test]
fn the_root_of_a_pane_is_the_git_root_of_its_directory() {
    let dir = temp("pane-root");
    touch(&dir, &["repo/.git/HEAD", "repo/deep/a", "plain/a"]);
    let repo = dir.join("repo");
    let plain = dir.join("plain");
    let of = |foreground: Option<&Path>, cwd: Option<&Path>| {
        let mut snapshot = snapshot(None, foreground, cwd);
        snapshot.terminals[0].terminal_id = "t1".into();
        // The answer is accepted as a root of the listing.
        root_of("t1", &snapshot).map(|root| allowed_root(&root, &snapshot).unwrap())
    };
    let real = |p: &Path| p.canonicalize().unwrap();
    assert_eq!(of(Some(&repo.join("deep")), Some(&plain)), Ok(real(&repo)));
    // A foreground directory outside a repository: the repository of `cwd` wins.
    assert_eq!(of(Some(&plain), Some(&repo.join("deep"))), Ok(real(&repo)));
    assert_eq!(of(None, Some(&plain)), Ok(real(&plain)));
    assert!(of(None, None).is_err());
    assert!(root_of("other", &snapshot(None, None, Some(&repo))).is_err());
}

#[test]
fn a_file_is_found_below_the_root_of_its_pane_only() {
    let dir = temp("pane-file");
    touch(&dir, &["repo/.git/HEAD", "repo/deep/a.rs", "other/b.rs"]);
    let repo = dir.join("repo");
    let mut snapshot = snapshot(None, None, Some(&repo.join("deep")));
    snapshot.terminals[0].terminal_id = "t1".into();
    let of = |path: PathBuf| file_of("t1", path.to_str().unwrap(), &snapshot).unwrap();
    let found = of(repo.join("deep/../deep/./a.rs")).unwrap();
    assert_eq!(found.path, "deep/a.rs");
    assert_eq!(found.root, root_of("t1", &snapshot).unwrap());
    // `..` leaves the root although the text starts with it.
    assert_eq!(of(repo.join("../other/b.rs")), None);
    assert_eq!(of(dir.join("other/b.rs")), None);
    assert_eq!(of(repo.join("deep")), None);
    assert_eq!(of(repo.join("missing.rs")), None);
    assert!(file_of("nope", "/x", &snapshot).is_err());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(dir.join("other/b.rs"), repo.join("link.rs")).unwrap();
        assert_eq!(of(repo.join("link.rs")), None);
    }
}

#[test]
fn only_space_directories_and_pane_roots_are_allowed() {
    let dir = temp("roots");
    touch(
        &dir,
        &[
            "space/sub/a",
            "repo/.git/HEAD",
            "repo/deep/a",
            "tree/.git",
            "tree/deep/a",
            "plain/a",
        ],
    );
    let at = |p: &str| dir.join(p);
    let check =
        |root: &str, snapshot: &Snapshot| allowed_root(at(root).to_str().unwrap(), snapshot);

    let space = snapshot(Some(&at("space")), None, None);
    assert_eq!(check("space", &space), Ok(at("space")));
    for other in ["space/sub", "", "plain", "none"] {
        assert_eq!(check(other, &space), Err(OUTSIDE_ROOTS.into()), "{other}");
    }

    // The git root of the foreground directory (a linked worktree), not of the start directory.
    let both = snapshot(None, Some(&at("tree/deep")), Some(&at("repo/deep")));
    assert_eq!(check("tree", &both), Ok(at("tree")));
    assert!(check("tree/deep", &both).is_err());
    assert!(check("repo", &both).is_err());

    // A foreground directory outside a repository leaves the git root of the start directory.
    let fallback = snapshot(None, Some(&at("plain")), Some(&at("repo/deep")));
    assert_eq!(check("repo", &fallback), Ok(at("repo")));
    assert!(check("plain", &fallback).is_err());

    // Without a repository the root is the directory itself.
    let plain = snapshot(None, None, Some(&at("plain")));
    assert_eq!(check("plain", &plain), Ok(at("plain")));
    assert!(check("", &plain).is_err());
    assert!(allowed_root("relative", &plain).is_err());
}

#[cfg(unix)]
#[test]
fn a_symlink_to_an_allowed_root_is_that_root_and_one_out_of_it_is_not() {
    let dir = temp("root-link");
    touch(&dir, &["space/a", "other/b"]);
    std::os::unix::fs::symlink(dir.join("space"), dir.join("link")).unwrap();
    std::os::unix::fs::symlink(dir.join("other"), dir.join("space/out")).unwrap();
    let snapshot = snapshot(Some(&dir.join("space")), None, None);
    let check = |p: &str| allowed_root(dir.join(p).to_str().unwrap(), &snapshot);
    assert_eq!(check("link"), Ok(dir.join("space")));
    assert!(check("space/out").is_err());
}

#[test]
fn the_search_skips_ignored_files_and_git() {
    let root = repo("search");
    let mut all = search(&root, "", 100);
    all.sort();
    assert_eq!(
        all,
        [
            ".env",
            ".github/ci.yml",
            ".gitignore",
            "README.md",
            "src/.gitignore",
            "src/Main.rs"
        ]
    );
    assert!(search(&root, "head", 100).is_empty());
}

#[test]
fn the_search_is_fuzzy_and_ranks_the_file_name_first() {
    let root = temp("fuzzy");
    touch(
        &root,
        &[
            "main/other.txt",
            "src/domain.rs",
            "src/main.rs",
            "src/app/FilePreview.ts",
        ],
    );
    assert_eq!(
        search(&root, "main.rs", 10),
        ["src/main.rs", "src/domain.rs"]
    );
    assert_eq!(search(&root, "MAIN", 10)[0], "src/main.rs");
    assert_eq!(search(&root, "fp", 10), ["src/app/FilePreview.ts"]);
    // Characters from the directories.
    assert_eq!(search(&root, "main oth", 10), ["main/other.txt"]);
    assert!(search(&root, "zzz", 10).is_empty());
}

#[test]
fn the_search_caps_the_results_and_the_walk() {
    let root = temp("cap");
    for i in 0..MAX_RESULTS + 5 {
        std::fs::write(root.join(format!("f{i:03}")), "").unwrap();
    }
    assert_eq!(search(&root, "f", 3).len(), 3);
    assert_eq!(search(&root, "f", usize::MAX).len(), MAX_RESULTS);
    assert!(search(&root, "f", 0).is_empty());
    // The walk goes by name, so a walk of two entries sees the first two files only.
    assert_eq!(search_capped(&root, "f", 10, 2), ["f000", "f001"]);
}

#[test]
fn a_burst_of_changes_is_one_call() {
    let (tx, rx) = mpsc::channel();
    for _ in 0..20 {
        tx.send(Msg::Changed).unwrap();
    }
    let (called, calls) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        coalesce(rx, Some(MAX_BURST), move || called.send(()).unwrap());
    });
    assert!(calls.recv_timeout(Duration::from_secs(10)).is_ok());
    tx.send(Msg::Stop).unwrap();
    thread.join().unwrap();
    assert!(calls.try_recv().is_err());
}

#[test]
fn a_stream_without_a_pause_still_reports() {
    let (tx, rx) = mpsc::channel();
    for _ in 0..3 {
        tx.send(Msg::Changed).unwrap();
    }
    tx.send(Msg::Stop).unwrap();
    let calls = std::cell::Cell::new(0);
    // No time for a burst: every change is reported by itself.
    coalesce(rx, Some(Duration::ZERO), || calls.set(calls.get() + 1));
    assert_eq!(calls.get(), 3);
}

#[test]
fn a_new_entry_is_reported() {
    let dir = temp("watch");
    let (tx, rx) = mpsc::channel();
    let _handle = watch(&dir, move || {
        let _ = tx.send(());
    })
    .expect("the directory can be watched");
    std::fs::write(dir.join("new.txt"), "x").unwrap();
    assert!(rx.recv_timeout(Duration::from_secs(10)).is_ok());
}

#[test]
fn reads_and_changes_of_git_alone_are_not_reported() {
    use notify::event::{AccessKind, AccessMode, CreateKind};
    use notify::{Event, EventKind};
    let create = |path: &str| Event::new(EventKind::Create(CreateKind::Any)).add_path(path.into());
    assert!(changes_entries(&create("/r/a.txt")));
    // An overflow of the watcher names no path.
    assert!(changes_entries(&Event::new(EventKind::Other)));
    assert!(!changes_entries(&create("/r/.git")));
    let open = EventKind::Access(AccessKind::Open(AccessMode::Any));
    assert!(!changes_entries(&Event::new(open).add_path("/r".into())));
}

#[test]
fn a_watch_stops_with_its_last_user() {
    let dir = temp("users");
    let watches = Watches::default();
    let key = ("root".to_owned(), "dir".to_owned());
    let (tx, rx) = mpsc::channel::<()>();
    let add = || {
        let tx = tx.clone();
        let handle = watch(&dir, move || {
            let _ = &tx;
        });
        watches.add(key.clone(), handle.expect("the directory can be watched"));
    };
    add();
    add();
    drop(tx);
    watches.release(&key);
    assert_eq!(rx.try_recv(), Err(mpsc::TryRecvError::Empty));
    watches.release(&key);
    // The watch thread ends and drops its sender.
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(10)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    );
    watches.release(&key);
}
