//! The review guide an agent writes about its change (`<worktree>/.agents/state/guide.json`,
//! `docs/guide.md`): the order in which the change should be read. Read only.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Component, Path};

use crate::changes::{same_commit, text, validate};
use crate::changes_content::read_worktree_file;
use crate::changes_files::{StateFile, read_state_file};
use crate::git::run_bytes;
use crate::trust::sha256_hex;

/// Limits of the format (`docs/guide.schema.json`); lengths count characters.
const MAX_SOURCE: usize = 100;
const MAX_SUMMARY: usize = 2000;
const MAX_STEPS: usize = 100;
const MAX_TITLE: usize = 120;
const MAX_TEXT: usize = 2000;
const MAX_REFS: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuideRef {
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(default, rename = "endLine", skip_serializing_if = "Option::is_none")]
    pub end_line: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuideStep {
    pub title: String,
    pub text: String,
    pub refs: Vec<GuideRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Guide {
    pub version: u32,
    pub sha: String,
    pub source: String,
    pub summary: String,
    pub steps: Vec<GuideStep>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum GuideResult {
    /// No guide file.
    None,
    Ok {
        /// `HEAD` of the worktree now.
        head: String,
        /// The guide was made for another commit than `head`.
        stale: bool,
        guide: Guide,
        /// The fingerprint of each referenced file that exists, by the path of the reference.
        fingerprints: BTreeMap<String, String>,
    },
    /// The file exists but is not valid; the diff still works.
    Invalid { error: String },
}

/// Not blank and at most `max` characters.
fn check_text(value: &str, max: usize, name: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("{name} must not be blank"));
    }
    if value.chars().count() > max {
        return Err(format!("{name} must be at most {max} characters"));
    }
    Ok(())
}

fn is_line_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// A path below the repository root made of normal names only.
fn is_relative_file(file: &str) -> bool {
    // `Path::components` drops a `.` inside a path and knows a drive prefix on Windows only.
    let drive = matches!(file.as_bytes(), [letter, b':', ..] if letter.is_ascii_alphabetic());
    !file.is_empty()
        && !drive
        && !file.split(std::path::is_separator).any(|part| part == ".")
        && Path::new(file)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

fn check_ref(r: &GuideRef) -> Result<(), String> {
    if !is_relative_file(&r.file) {
        return Err("file must be a path relative to the repository root".into());
    }
    if r.line == Some(0) {
        return Err("line must be at least 1".into());
    }
    match (r.line, r.end_line) {
        (None, Some(_)) => Err("endLine needs a line".into()),
        (Some(l), Some(e)) if e < l => Err("endLine must not be before line".into()),
        _ => Ok(()),
    }
}

fn check_step(step: &GuideStep, at: &str) -> Result<(), String> {
    let here = |e: String| format!("{at}: {e}");
    check_text(&step.title, MAX_TITLE, "title").map_err(here)?;
    if step.title.contains(is_line_break) {
        return Err(here("title must be one line".into()));
    }
    check_text(&step.text, MAX_TEXT, "text").map_err(here)?;
    if !(1..=MAX_REFS).contains(&step.refs.len()) {
        return Err(here(format!("refs must have 1 to {MAX_REFS} entries")));
    }
    for (j, r) in step.refs.iter().enumerate() {
        check_ref(r).map_err(|e| format!("{at}.refs[{j}]: {e}"))?;
    }
    Ok(())
}

/// Parses and validates the text of a guide file (the rules of `docs/guide.md`).
pub fn parse_guide(src: &str) -> Result<Guide, String> {
    let g: Guide = serde_json::from_str(src).map_err(|e| e.to_string())?;
    if g.version != 1 {
        return Err(format!("unsupported version {} (expected 1)", g.version));
    }
    let hex = g.sha.bytes().all(|b| b.is_ascii_hexdigit());
    if !hex || !(7..=64).contains(&g.sha.len()) {
        return Err("sha must be 7 to 64 hexadecimal characters".into());
    }
    if g.source.chars().count() > MAX_SOURCE {
        return Err(format!("source must be at most {MAX_SOURCE} characters"));
    }
    check_text(&g.summary, MAX_SUMMARY, "summary")?;
    if !(1..=MAX_STEPS).contains(&g.steps.len()) {
        return Err(format!("steps must have 1 to {MAX_STEPS} entries"));
    }
    for (i, step) in g.steps.iter().enumerate() {
        check_step(step, &format!("steps[{i}]"))?;
    }
    Ok(g)
}

/// A directory above `file` (below `top`) is a symlink.
fn behind_symlink(top: &str, file: &str) -> bool {
    Path::new(file)
        .ancestors()
        .skip(1)
        .filter(|dir| !dir.as_os_str().is_empty())
        .any(|dir| {
            std::fs::symlink_metadata(Path::new(top).join(dir))
                .is_ok_and(|meta| meta.file_type().is_symlink())
        })
}

/// What tells whether a referenced file changed: the SHA-256 of its content (of the target for a
/// symlink, which is not followed), `size:<bytes>` above the content limit. No entry for a file
/// that does not exist in the working tree.
fn fingerprints(top: &str, guide: &Guide) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for file in guide.steps.iter().flat_map(|s| &s.refs).map(|r| &r.file) {
        if found.contains_key(file) || behind_symlink(top, file) {
            continue;
        }
        let fingerprint = match read_worktree_file(top, file) {
            Ok(Some(content)) => sha256_hex(&content),
            Ok(None) => continue,
            Err(()) => match std::fs::symlink_metadata(Path::new(top).join(file)) {
                Ok(meta) => format!("size:{}", meta.len()),
                Err(_) => continue,
            },
        };
        found.insert(file.clone(), fingerprint);
    }
    found
}

fn guide_in(top: &str) -> Result<GuideResult, String> {
    let invalid = |error: String| Ok(GuideResult::Invalid { error });
    let src = match read_state_file(top, "guide.json")? {
        StateFile::Missing => return Ok(GuideResult::None),
        StateFile::Invalid(error) => return invalid(error),
        StateFile::Text(src) => src,
    };
    match parse_guide(&src) {
        Ok(guide) => {
            let head = run_bytes(top, &["rev-parse", "HEAD"])
                .map(|b| text(&b).trim().to_owned())
                .unwrap_or_default();
            let stale = !same_commit(&guide.sha, &head);
            let fingerprints = fingerprints(top, &guide);
            Ok(GuideResult::Ok {
                head,
                stale,
                guide,
                fingerprints,
            })
        }
        Err(error) => invalid(error),
    }
}

/// The review guide of the worktree `dir` (`<worktree>/.agents/state/guide.json`).
pub fn guide(dir: &str, home: Option<&Path>) -> Result<GuideResult, String> {
    guide_in(&validate(dir, home)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::changes_files::MAX_STATE_FILE;
    use crate::test_dir::TestDir;
    use serde_json::{Value, json};
    use std::path::PathBuf;

    const GUIDE: &str = include_str!("../fixtures/guide.json");
    const GUIDE_INVALID: &str = include_str!("../fixtures/guide-invalid.json");
    const FIXTURE_SHA: &str = "0123456789abcdef0123456789abcdef01234567";

    /// The valid fixture with the value at the JSON pointer `at` set (added when missing).
    fn edited(at: &str, value: Value) -> Result<Guide, String> {
        let mut doc: Value = serde_json::from_str(GUIDE).unwrap();
        let (parent, key) = at.rsplit_once('/').unwrap();
        let parent = doc.pointer_mut(parent).unwrap();
        match parent {
            Value::Array(list) => list[key.parse::<usize>().unwrap()] = value,
            _ => parent[key] = value,
        }
        parse_guide(&doc.to_string())
    }

    fn rejected(at: &str, value: Value, expected: &str) {
        let err = edited(at, value.clone()).unwrap_err();
        assert!(err.contains(expected), "{at} = {value}: {err}");
    }

    #[test]
    fn parses_the_guide_fixture() {
        let g = parse_guide(GUIDE).unwrap();
        assert_eq!(g.source, "write-review-guide");
        assert_eq!(g.steps.len(), 2);
        assert_eq!(g.steps[0].refs[0].line, None);
        assert_eq!(g.steps[0].refs[1].end_line, Some(40));
        assert_eq!(g.steps[1].refs[0].file, "src/b.ts");
        // Absent options stay absent for the frontend, and `endLine` keeps its name.
        let back = serde_json::to_value(&g).unwrap();
        assert_eq!(back, serde_json::from_str::<Value>(GUIDE).unwrap());
    }

    #[test]
    fn rejects_an_invalid_guide() {
        let err = parse_guide(GUIDE_INVALID).unwrap_err();
        assert_eq!(err, "steps[0].refs[0]: line must be at least 1");
        assert!(parse_guide("{").is_err());
        rejected("/version", json!(2), "version");
        for sha in ["abc123", &"a".repeat(65), "xyz1234"] {
            rejected("/sha", json!(sha), "sha");
        }
        rejected("/summary", json!(" \n"), "summary must not be blank");
        rejected(
            "/summary",
            json!("a".repeat(2001)),
            "summary must be at most",
        );
        rejected("/source", json!("a".repeat(101)), "source must be at most");
        let step = serde_json::from_str::<Value>(GUIDE).unwrap()["steps"][0].clone();
        rejected("/steps", json!([]), "steps must have");
        rejected("/steps", json!(vec![step; 101]), "steps must have");
        let title = "/steps/1/title";
        rejected(title, json!(" "), "steps[1]: title must not be blank");
        rejected(
            title,
            json!("a".repeat(121)),
            "steps[1]: title must be at most",
        );
        for broken in ["a\nb", "a\rb", "a\u{2028}b"] {
            rejected(title, json!(broken), "steps[1]: title must be one line");
        }
        let text = "/steps/1/text";
        rejected(text, json!("\t"), "steps[1]: text must not be blank");
        rejected(
            text,
            json!("a".repeat(2001)),
            "steps[1]: text must be at most",
        );
        let refs = "/steps/0/refs";
        rejected(refs, json!([]), "steps[0]: refs must have");
        rejected(
            refs,
            json!(vec![json!({"file": "a"}); 21]),
            "steps[0]: refs must have",
        );
        let second = "/steps/0/refs/1";
        rejected(
            second,
            json!({"file": "a", "line": 0}),
            "steps[0].refs[1]: line must be at least 1",
        );
        rejected(
            second,
            json!({"file": "a", "line": 5, "endLine": 4}),
            "steps[0].refs[1]: endLine must not be before line",
        );
        rejected(
            second,
            json!({"file": "a", "endLine": 4}),
            "steps[0].refs[1]: endLine needs a line",
        );
        for at in ["/extra", "/steps/0/extra", "/steps/0/refs/0/extra"] {
            rejected(at, json!(1), "unknown field `extra`");
        }
    }

    #[test]
    fn the_limits_are_inclusive_and_count_characters() {
        // Two bytes each in UTF-8.
        let chars = |n: usize| json!("ä".repeat(n));
        edited("/source", chars(100)).unwrap();
        edited("/source", json!("")).unwrap();
        edited("/summary", chars(2000)).unwrap();
        edited("/steps/0/title", chars(120)).unwrap();
        edited("/steps/0/text", chars(2000)).unwrap();
        edited("/steps/0/refs", json!(vec![json!({"file": "a"}); 20])).unwrap();
        let step = serde_json::from_str::<Value>(GUIDE).unwrap()["steps"][0].clone();
        edited("/steps", json!(vec![step; 100])).unwrap();
        edited("/sha", json!("abc1234")).unwrap();
        edited("/sha", json!("A".repeat(64))).unwrap();
        edited(
            "/steps/0/refs/0",
            json!({"file": "a", "line": 7, "endLine": 7}),
        )
        .unwrap();
    }

    #[test]
    fn a_referenced_file_is_made_of_normal_names() {
        let file = "/steps/0/refs/0/file";
        for bad in [
            "",
            "/etc/passwd",
            "C:/a",
            "c:a",
            ".",
            "./a",
            "a/./b",
            "a/.",
            "..",
            "../a",
            "a/../b",
        ] {
            rejected(file, json!(bad), "steps[0].refs[0]: file must be");
        }
        for good in ["a", "src/a b.rs", ".github/x.yml", "a/..b", "a..", "..."] {
            edited(file, json!(good)).unwrap();
        }
    }

    /// The schema states the limits the parser enforces.
    #[test]
    fn the_schema_has_the_limits_of_the_parser() {
        let schema: Value =
            serde_json::from_str(include_str!("../../docs/guide.schema.json")).unwrap();
        let limit = |at: &str| schema.pointer(at).and_then(Value::as_u64);
        let step = "/properties/steps/items/properties";
        for (at, max) in [
            ("/properties/source/maxLength".into(), MAX_SOURCE),
            ("/properties/summary/maxLength".into(), MAX_SUMMARY),
            ("/properties/steps/maxItems".into(), MAX_STEPS),
            (format!("{step}/title/maxLength"), MAX_TITLE),
            (format!("{step}/text/maxLength"), MAX_TEXT),
            (format!("{step}/refs/maxItems"), MAX_REFS),
        ] {
            assert_eq!(limit(&at), Some(max as u64), "{at}");
        }
    }

    /// The prompt of *Write review guide* tells the agent the limits the parser enforces.
    #[test]
    fn the_prompt_of_the_action_has_the_limits_of_the_parser() {
        let prompt = crate::agent_actions::defaults()
            .into_iter()
            .find(|s| s.id == "write-review-guide")
            .unwrap()
            .prompt;
        // The summary and the text of a step share one wording, so each is found by its field.
        for limit in [
            format!("where to start reading, at most {MAX_SUMMARY} characters"),
            format!("what to check, at most {MAX_TEXT} characters"),
            format!("title (one line, at most {MAX_TITLE} characters)"),
            format!("1 to {MAX_STEPS} steps"),
            format!("1 to {MAX_REFS} references"),
        ] {
            assert!(prompt.contains(&limit), "{limit}");
        }
    }

    fn git(dir: &Path, args: &[&str]) -> String {
        let out = crate::test_env::command("git", dir)
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    /// A repository with one commit.
    fn repo() -> TestDir {
        let dir = TestDir::new("poimen-changes-guide-");
        git(&dir, &["init", "-b", "main"]);
        git(&dir, &["commit", "--allow-empty", "-m", "init"]);
        dir
    }

    fn state_of(dir: &Path) -> PathBuf {
        let state = dir.join(".agents/state");
        std::fs::create_dir_all(&state).unwrap();
        state
    }

    fn read(dir: &Path) -> GuideResult {
        guide(&dir.to_string_lossy(), None).unwrap()
    }

    fn invalid(error: &str) -> GuideResult {
        GuideResult::Invalid {
            error: error.into(),
        }
    }

    #[test]
    fn the_guide_is_read_from_the_worktree() {
        let dir = repo();
        assert_eq!(read(&dir), GuideResult::None);
        // Reading creates nothing.
        assert!(!dir.join(".agents").exists());
        let file = state_of(&dir).join("guide.json");
        assert_eq!(read(&dir), GuideResult::None);
        let head = git(&dir, &["rev-parse", "HEAD"]);

        let current = GUIDE.replace(FIXTURE_SHA, &head[..7]);
        std::fs::write(&file, &current).unwrap();
        // A directory below the top level reads the same file.
        std::fs::create_dir(dir.join("sub")).unwrap();
        assert_eq!(
            read(&dir.join("sub")),
            GuideResult::Ok {
                head: head.clone(),
                stale: false,
                guide: parse_guide(&current).unwrap(),
                // None of the referenced files exists.
                fingerprints: BTreeMap::new(),
            }
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), current);

        std::fs::write(&file, GUIDE).unwrap();
        assert!(matches!(read(&dir), GuideResult::Ok { stale: true, .. }));
        std::fs::write(&file, GUIDE_INVALID).unwrap();
        assert_eq!(
            read(&dir),
            invalid("steps[0].refs[0]: line must be at least 1")
        );
        std::fs::write(&file, vec![b' '; MAX_STATE_FILE as usize + 1]).unwrap();
        assert_eq!(read(&dir), invalid("guide.json is too large (limit 1 MiB)"));
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert_eq!(read(&dir), invalid("guide.json is not a regular file"));
    }

    /// A guide whose one step references `files`.
    fn guide_of(files: &[&str]) -> String {
        let refs: Vec<Value> = files.iter().map(|f| json!({"file": f})).collect();
        let mut doc: Value = serde_json::from_str(GUIDE).unwrap();
        doc["steps"] = json!([{"title": "t", "text": "t", "refs": refs}]);
        doc.to_string()
    }

    fn prints(dir: &Path) -> Vec<(String, String)> {
        match read(dir) {
            GuideResult::Ok { fingerprints, .. } => fingerprints.into_iter().collect(),
            other => panic!("{other:?}"),
        }
    }

    fn pair(file: &str, fingerprint: &str) -> (String, String) {
        (file.into(), fingerprint.into())
    }

    /// SHA-256 of `abc`.
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn each_referenced_file_has_the_fingerprint_of_its_content() {
        let dir = repo();
        let refs = ["a.txt", "a.txt", "gone.txt", "sub", "big.bin", "max.bin"];
        std::fs::write(state_of(&dir).join("guide.json"), guide_of(&refs)).unwrap();
        std::fs::write(dir.join("a.txt"), "abc").unwrap();
        std::fs::create_dir(dir.join("sub")).unwrap();
        let max = 1024 * 1024;
        std::fs::write(dir.join("big.bin"), vec![0; max + 1]).unwrap();
        std::fs::write(dir.join("max.bin"), vec![0; max]).unwrap();
        // SHA-256 of 1 MiB of zero bytes.
        let zeros = "30e14955ebf1352266dc2ff8067e68104607e750abb9d3b36582b8af909fcb58";
        assert_eq!(
            prints(&dir),
            [
                pair("a.txt", ABC),
                pair("big.bin", "size:1048577"),
                pair("max.bin", zeros),
            ]
        );
        std::fs::write(dir.join("a.txt"), "abd").unwrap();
        assert_eq!(
            prints(&dir)[0],
            pair(
                "a.txt",
                "a52d159f262b2c6ddb724a61840befc36eb30c88877a4030b65cbe86298449c9"
            )
        );
        std::fs::remove_file(dir.join("a.txt")).unwrap();
        assert_eq!(prints(&dir)[0], pair("big.bin", "size:1048577"));
    }

    #[test]
    #[cfg(unix)] // symlinks need privileges on Windows
    fn a_fingerprint_follows_no_symlink() {
        use std::os::unix::fs::symlink;
        let dir = repo();
        let outside = TestDir::new("poimen-changes-guide-linked-");
        std::fs::write(outside.join("secret"), "not abc").unwrap();
        let refs = ["link", "linked/secret"];
        std::fs::write(state_of(&dir).join("guide.json"), guide_of(&refs)).unwrap();
        // The link itself is its target, never the content behind it.
        symlink("abc", dir.join("link")).unwrap();
        std::fs::write(dir.join("abc"), "other").unwrap();
        symlink(&*outside, dir.join("linked")).unwrap();
        assert_eq!(prints(&dir), [pair("link", ABC)]);
    }

    #[test]
    fn a_directory_outside_a_repository_is_an_error() {
        let dir = TestDir::new("poimen-changes-guide-plain-");
        let err = guide(&dir.to_string_lossy(), None).unwrap_err();
        assert!(err.contains("not in a git repository"), "{err}");
    }

    #[test]
    #[cfg(unix)] // symlinks need privileges on Windows
    fn symlinks_are_not_followed() {
        use std::os::unix::fs::symlink;
        let dir = repo();
        let outside = TestDir::new("poimen-changes-guide-outside-");
        std::fs::write(state_of(&outside).join("guide.json"), GUIDE).unwrap();
        let target = outside.join(".agents/state/guide.json");

        let state = state_of(&dir);
        symlink(&target, state.join("guide.json")).unwrap();
        assert_eq!(read(&dir), invalid("guide.json is not a regular file"));

        std::fs::remove_dir_all(&state).unwrap();
        symlink(outside.join(".agents/state"), &state).unwrap();
        assert_eq!(read(&dir), GuideResult::None);

        std::fs::remove_dir_all(dir.join(".agents")).unwrap();
        symlink(outside.join(".agents"), dir.join(".agents")).unwrap();
        assert_eq!(read(&dir), GuideResult::None);
    }
}
