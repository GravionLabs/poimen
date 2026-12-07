use super::*;
use crate::test_dir::TestDir;

const CRON: &str = "0 9 * * *";
const ZONE: &str = "Europe/Zurich";

fn reserved(dir: &Path) -> Reserved {
    Reserved {
        home: Some(dir.join("home")),
        config: vec![dir.join("home/.claude"), dir.join("home/.config/poimen")],
    }
}

fn make(dir: &Path, parent: &Path, name: &str) -> Result<PathBuf, Refusal> {
    let git = OsStr::new("git");
    create_with(
        parent,
        name,
        "I watch.",
        CRON,
        ZONE,
        &reserved(dir),
        git,
        |_| Ok(()),
    )
}

fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .expect("a directory")
        .map(|e| {
            e.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

fn read(path: PathBuf) -> String {
    fs::read_to_string(path).expect("a file")
}

#[test]
fn creates_the_home_of_a_bot() {
    let dir = TestDir::new("poimen-bots-");
    let parent = dir.join("a/b");
    let home = create(
        &parent,
        "watcher",
        "  I watch the build.\n",
        "0  9 * * 1",
        ZONE,
    )
    .expect("a bot");
    assert_eq!(home, parent.join("watcher"));
    assert_eq!(
        entries(&home),
        [".agents", ".git", ".gitignore", "MEMORY.md", "SOUL.md"]
    );
    assert!(home.join(".git/HEAD").is_file());
    assert_eq!(read(home.join("SOUL.md")), "I watch the build.\n");
    assert_eq!(read(home.join("MEMORY.md")), "# Memory\n");
    assert_eq!(read(home.join(".gitignore")), "inbox/\n");
    let script = read(home.join(".agents/scripts/watcher.md"));
    assert!(script.contains("harness: claude\ntools: [Read, Grep, Glob, Edit, Write]\n"));
    assert!(
        script
            .contains("triggers:\n  - schedule: \"0 9 * * 1\"\n    timezone: \"Europe/Zurich\"\n")
    );
    for named in ["`SOUL.md`", "`MEMORY.md`", "`inbox/`", "update `MEMORY.md`"] {
        assert!(script.contains(named), "{named}");
    }
}

#[test]
fn refuses_bad_input_and_writes_nothing() {
    let dir = TestDir::new("poimen-bots-");
    let parent = dir.join("bots");
    let long = "a".repeat(65);
    let git = OsStr::new("git");
    let cases = [
        (parent.clone(), "", "I", CRON, ZONE, "the name", Field::Name),
        (
            parent.clone(),
            "-a",
            "I",
            CRON,
            ZONE,
            "the name",
            Field::Name,
        ),
        (
            parent.clone(),
            "A",
            "I",
            CRON,
            ZONE,
            "the name",
            Field::Name,
        ),
        (
            parent.clone(),
            "a/b",
            "I",
            CRON,
            ZONE,
            "the name",
            Field::Name,
        ),
        (
            parent.clone(),
            long.as_str(),
            "I",
            CRON,
            ZONE,
            "the name",
            Field::Name,
        ),
        (
            PathBuf::from("bots"),
            "a",
            "I",
            CRON,
            ZONE,
            "absolute path",
            Field::Parent,
        ),
        (
            parent.join(".."),
            "a",
            "I",
            CRON,
            ZONE,
            "without `..`",
            Field::Parent,
        ),
        (
            parent.clone(),
            "a",
            " \n",
            CRON,
            ZONE,
            "identity",
            Field::Identity,
        ),
        (
            parent.clone(),
            "a",
            "I",
            "0 9 * *",
            ZONE,
            "five fields",
            Field::Cron,
        ),
        (
            parent.clone(),
            "a",
            "I",
            "99 9 * * *",
            ZONE,
            "invalid cron",
            Field::Cron,
        ),
        (
            parent.clone(),
            "a",
            "I",
            CRON,
            "Mars/Base",
            "unknown time zone",
            Field::Timezone,
        ),
    ];
    for (parent, name, identity, cron, zone, reason, field) in cases {
        let error = create_with(
            &parent,
            name,
            identity,
            cron,
            zone,
            &reserved(&dir),
            git,
            |_| Ok(()),
        )
        .expect_err(reason);
        assert!(error.message.contains(reason), "{error:?}");
        assert_eq!(error.field, Some(field), "{error:?}");
    }
    assert!(entries(&dir).is_empty());
}

#[test]
fn never_takes_over_an_existing_target() {
    let dir = TestDir::new("poimen-bots-");
    fs::create_dir_all(dir.join("full")).expect("a directory");
    fs::write(dir.join("full/SOUL.md"), "mine").expect("a file");
    fs::create_dir(dir.join("empty")).expect("a directory");
    fs::write(dir.join("file"), "mine").expect("a file");
    for name in ["full", "empty", "file"] {
        let error = make(&dir, &dir, name).expect_err("exists");
        assert!(error.message.contains("exists already"), "{error:?}");
        assert_eq!(error.field, Some(Field::Name));
    }
    assert_eq!(read(dir.join("full/SOUL.md")), "mine");
    assert_eq!(entries(&dir.join("full")), ["SOUL.md"]);
    assert!(entries(&dir.join("empty")).is_empty());
    assert_eq!(read(dir.join("file")), "mine");
}

#[test]
fn refuses_the_home_and_the_user_configuration() {
    let dir = TestDir::new("poimen-bots-");
    let cases = [
        (dir.to_path_buf(), "home"),
        (dir.join("home/.claude"), "bot"),
        (dir.join("home/.claude/bots"), "bot"),
        (dir.join("home/.config"), "poimen"),
    ];
    for (parent, name) in cases {
        let error = make(&dir, &parent, name).expect_err("reserved");
        assert!(error.message.contains("a bot cannot live in"), "{error:?}");
        assert_eq!(error.field, Some(Field::Parent));
    }
    assert!(entries(&dir).is_empty());
    make(&dir, &dir.join("home/poimen-bots"), "bot").expect("below the home is fine");
}

#[cfg(unix)]
#[test]
fn follows_a_link_into_the_user_configuration() {
    let dir = TestDir::new("poimen-bots-");
    fs::create_dir_all(dir.join("home/.claude")).expect("a directory");
    std::os::unix::fs::symlink(dir.join("home/.claude"), dir.join("link")).expect("a link");
    make(&dir, &dir.join("link"), "bot").expect_err("reserved");
    assert!(entries(&dir.join("home/.claude")).is_empty());
}

#[test]
fn a_failure_removes_only_what_the_call_created() {
    let dir = TestDir::new("poimen-bots-");
    fs::write(dir.join("kept"), "mine").expect("a file");
    let missing = dir.join("no-such-git");
    // The files are written when `git init` fails.
    let error = create_with(
        &dir.join("a/b"),
        "bot",
        "I",
        CRON,
        ZONE,
        &reserved(&dir),
        missing.as_os_str(),
        |_| Ok(()),
    )
    .expect_err("no git");
    assert!(
        error.message.contains("git could not be started"),
        "{error:?}"
    );
    assert_eq!(error.field, None);
    assert_eq!(entries(&dir), ["kept"]);
}

#[test]
fn drops_doubled_separators_of_the_parent() {
    let dir = TestDir::new("poimen-bots-");
    let doubled = PathBuf::from(format!("{}//bots/", dir.display()));
    let home = make(&dir, &doubled, "bot").expect("a bot");
    assert_eq!(home.as_os_str(), dir.join("bots").join("bot").as_os_str());
}
