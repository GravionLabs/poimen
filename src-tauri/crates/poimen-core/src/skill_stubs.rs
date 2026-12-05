//! Skill stubs in an agent's skill directory (#1345): `poimen skills install|uninstall` and the
//! Settings button. A stub is a short `SKILL.md` per guide that tells the agent to read the guide
//! from the `poimen` binary (`poimen skills get <topic>`), so the text always matches the installed
//! version. A manifest next to the stubs records the SHA-256 of every file poimen wrote: a file is
//! replaced or removed only while it still has that hash; a file the user changed is kept.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::trust::sha256_hex;

/// The manifest, in the skill directory next to the stub directories.
pub const MANIFEST: &str = ".poimen-skills.json";

/// A guide of `poimen skills get`: its topic and the line that tells an agent when to load it.
/// `poimen-console/src/skills.rs` holds the texts; a test there keeps both lists equal.
pub struct Topic {
    pub topic: &'static str,
    pub summary: &'static str,
}

pub const TOPICS: &[Topic] = &[Topic {
    topic: "poimen",
    summary: "poimen console: spaces, tabs, terminals, agent sessions and the MCP server",
}];

/// A file poimen writes: its path relative to the skill directory and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stub {
    pub path: String,
    pub content: String,
}

/// The stubs of every topic: `<topic>/SKILL.md`.
pub fn stubs() -> Vec<Stub> {
    TOPICS
        .iter()
        .map(|t| Stub {
            path: format!("{}/SKILL.md", t.topic),
            content: format!(
                "---\nname: {topic}\ndescription: {summary}. Use when a task needs the `poimen` \
                 command or the poimen MCP tools.\n---\n\n# {topic}\n\nThis stub was installed by \
                 `poimen skills install`. The guide comes from the `poimen` binary, so it matches \
                 the installed version. Run:\n\n```sh\npoimen skills get {topic}\n```\n\nand \
                 follow what it prints.\n",
                topic = t.topic,
                summary = t.summary,
            ),
        })
        .collect()
}

/// What install or uninstall does (or would do) with one file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "action")]
pub enum Action {
    /// New file.
    Write,
    /// The file still had the hash poimen wrote: replaced by the new text.
    Update,
    /// Already the current text.
    Unchanged,
    /// Removed: it still had the hash poimen wrote.
    Remove,
    /// Recorded, but no longer there.
    Missing,
    /// Left alone, with the reason (changed by the user, not written by poimen, a link).
    Skip { reason: String },
}

/// One file and its action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub path: PathBuf,
    #[serde(flatten)]
    pub action: Action,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Manifest {
    /// Relative path (with `/`) to the SHA-256 of the text poimen wrote.
    files: BTreeMap<String, String>,
}

fn read_manifest(dir: &Path) -> io::Result<Manifest> {
    match fs::read_to_string(dir.join(MANIFEST)) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}: {e}", dir.join(MANIFEST).display()),
            )
        }),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Manifest::default()),
        Err(e) => Err(e),
    }
}

fn write_manifest(dir: &Path, m: &Manifest) -> io::Result<()> {
    let path = dir.join(MANIFEST);
    if m.files.is_empty() {
        return match fs::remove_file(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let text = serde_json::to_string_pretty(m).map_err(io::Error::other)?;
    write_atomic(&path, &format!("{text}\n"))
}

fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".poimen-tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

/// A manifest key as a path below `dir`; `None` for anything but plain names (`..`, absolute).
fn below(dir: &Path, rel: &str) -> Option<PathBuf> {
    let rel = Path::new(rel);
    rel.components()
        .all(|c| matches!(c, Component::Normal(_)))
        .then(|| dir.join(rel))
}

/// The current state of a file: absent, a link or other non-file, or a file with its hash.
enum Current {
    Absent,
    NotAFile,
    File(String),
}

fn current(path: &Path) -> io::Result<Current> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Current::Absent),
        Err(e) => Err(e),
        Ok(m) if !m.file_type().is_file() => Ok(Current::NotAFile),
        Ok(_) => Ok(Current::File(sha256_hex(fs::read(path)?))),
    }
}

fn install_action(cur: &Current, new: &str, recorded: Option<&String>) -> Action {
    match cur {
        Current::Absent => Action::Write,
        Current::NotAFile => Action::Skip {
            reason: "not a regular file (a link or a directory); left alone".into(),
        },
        Current::File(h) if h == new => Action::Unchanged,
        Current::File(h) if recorded == Some(h) => Action::Update,
        Current::File(_) if recorded.is_some() => Action::Skip {
            reason: "changed since poimen wrote it; kept".into(),
        },
        Current::File(_) => Action::Skip {
            reason: "not written by poimen; kept".into(),
        },
    }
}

/// What `install` would do in `dir`, without writing anything (the Settings list, `--dry-run`).
pub fn plan(dir: &Path, stubs: &[Stub]) -> io::Result<Vec<Outcome>> {
    let manifest = read_manifest(dir)?;
    stubs
        .iter()
        .map(|s| {
            let path = dir.join(&s.path);
            let action = install_action(
                &current(&path)?,
                &sha256_hex(&s.content),
                manifest.files.get(&s.path),
            );
            Ok(Outcome { path, action })
        })
        .collect()
}

/// Writes the stubs into `dir` (made when missing): a new file, or one that still has the hash
/// poimen recorded. A changed file is skipped and keeps its old record, so it is updated again
/// once the user restores it.
pub fn install(dir: &Path, stubs: &[Stub]) -> io::Result<Vec<Outcome>> {
    let mut manifest = read_manifest(dir)?;
    let mut out = Vec::new();
    for s in stubs {
        let path = dir.join(&s.path);
        let hash = sha256_hex(&s.content);
        let action = install_action(&current(&path)?, &hash, manifest.files.get(&s.path));
        match action {
            Action::Write | Action::Update => {
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent)?;
                }
                write_atomic(&path, &s.content)?;
                manifest.files.insert(s.path.clone(), hash);
            }
            Action::Unchanged => {
                manifest.files.insert(s.path.clone(), hash);
            }
            _ => {}
        }
        out.push(Outcome { path, action });
    }
    if !manifest.files.is_empty() {
        fs::create_dir_all(dir)?;
    }
    write_manifest(dir, &manifest)?;
    Ok(out)
}

/// Removes the files of the manifest of `dir` that still have the recorded hash (and their
/// directory when it is then empty). A changed file is kept with its record; the manifest goes
/// when no record is left.
pub fn uninstall(dir: &Path) -> io::Result<Vec<Outcome>> {
    let mut manifest = read_manifest(dir)?;
    let mut out = Vec::new();
    let mut kept = BTreeMap::new();
    for (rel, hash) in std::mem::take(&mut manifest.files) {
        let Some(path) = below(dir, &rel) else {
            out.push(Outcome {
                path: PathBuf::from(&rel),
                action: Action::Skip {
                    reason: "not a path inside the skill directory; ignored".into(),
                },
            });
            continue;
        };
        let action = match current(&path)? {
            Current::Absent => Action::Missing,
            Current::File(h) if h == hash => {
                fs::remove_file(&path)?;
                if let Some(parent) = path.parent().filter(|p| *p != dir) {
                    // Only an empty directory goes; anything else of the user's stays.
                    let _ = fs::remove_dir(parent);
                }
                Action::Remove
            }
            Current::File(_) => {
                kept.insert(rel, hash);
                Action::Skip {
                    reason: "changed since poimen wrote it; kept".into(),
                }
            }
            Current::NotAFile => {
                kept.insert(rel, hash);
                Action::Skip {
                    reason: "not a regular file (a link or a directory); left alone".into(),
                }
            }
        };
        out.push(Outcome { path, action });
    }
    manifest.files = kept;
    write_manifest(dir, &manifest)?;
    Ok(out)
}

/// Whether `dir` has a manifest (something to uninstall).
pub fn installed(dir: &Path) -> bool {
    dir.join(MANIFEST).is_file()
}

/// The agents a command acts on, with their skill directory: `agent` when named (it must have a
/// skill directory), else every harness for which `pick` holds. Two agents on one directory count
/// once.
pub fn targets(
    harnesses: &[crate::harness::Harness],
    home: &Path,
    agent: Option<&str>,
    pick: impl Fn(&Path) -> bool,
) -> Result<Vec<(String, PathBuf)>, String> {
    let with_dir = || {
        harnesses
            .iter()
            .filter_map(|h| Some((h.id.clone(), crate::harness::skills_dir_path(h, home)?)))
    };
    let mut out: Vec<(String, PathBuf)> = match agent {
        Some(id) => {
            let h = harnesses.iter().find(|h| h.id == id).ok_or_else(|| {
                let ids: Vec<_> = with_dir().map(|(id, _)| id).collect();
                format!(
                    "unknown agent `{id}`; agents with a skill directory: {}",
                    ids.join(", ")
                )
            })?;
            let dir = crate::harness::skills_dir_path(h, home).ok_or_else(|| {
                format!("agent `{id}` has no skill directory; set `skillsDir` of its harness")
            })?;
            vec![(id.to_owned(), dir)]
        }
        None => with_dir().filter(|(_, d)| pick(d)).collect(),
    };
    let mut seen = Vec::new();
    out.retain(|(_, d)| {
        let new = !seen.contains(d);
        seen.push(d.clone());
        new
    });
    Ok(out)
}

/// The agent's own config directory exists (`~/.claude` for `~/.claude/skills`): the agent is
/// set up on this machine, so its skill directory may be made.
pub fn agent_present(dir: &Path) -> bool {
    dir.is_dir() || dir.parent().is_some_and(Path::is_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stub(path: &str, content: &str) -> Stub {
        Stub {
            path: path.into(),
            content: content.into(),
        }
    }

    fn actions(o: &[Outcome]) -> Vec<Action> {
        o.iter().map(|o| o.action.clone()).collect()
    }

    #[test]
    fn every_topic_has_a_stub_with_frontmatter_that_names_the_command() {
        let s = stubs();
        assert_eq!(s.len(), TOPICS.len());
        for (stub, t) in s.iter().zip(TOPICS) {
            assert_eq!(stub.path, format!("{}/SKILL.md", t.topic));
            assert!(
                stub.content
                    .starts_with(&format!("---\nname: {}\n", t.topic))
            );
            assert!(
                stub.content
                    .contains(&format!("poimen skills get {}", t.topic))
            );
        }
    }

    #[test]
    fn plan_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("skills");
        let o = plan(&dir, &[stub("a/SKILL.md", "x")]).unwrap();
        assert_eq!(actions(&o), [Action::Write]);
        assert_eq!(o[0].path, dir.join("a/SKILL.md"));
        assert!(!dir.exists());
    }

    #[test]
    fn install_update_keep_and_uninstall() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let v1 = [stub("a/SKILL.md", "one"), stub("b/SKILL.md", "one")];
        assert_eq!(
            actions(&install(dir, &v1).unwrap()),
            [Action::Write, Action::Write]
        );
        assert_eq!(
            actions(&install(dir, &v1).unwrap()),
            [Action::Unchanged, Action::Unchanged]
        );
        fs::write(dir.join("b/SKILL.md"), "mine").unwrap();
        let v2 = [stub("a/SKILL.md", "two"), stub("b/SKILL.md", "two")];
        let o = install(dir, &v2).unwrap();
        assert_eq!(o[0].action, Action::Update);
        assert!(matches!(o[1].action, Action::Skip { .. }));
        assert_eq!(fs::read_to_string(dir.join("a/SKILL.md")).unwrap(), "two");
        assert_eq!(fs::read_to_string(dir.join("b/SKILL.md")).unwrap(), "mine");

        let o = uninstall(dir).unwrap();
        assert_eq!(o[0].action, Action::Remove);
        assert!(matches!(o[1].action, Action::Skip { .. }));
        assert!(!dir.join("a").exists());
        assert_eq!(fs::read_to_string(dir.join("b/SKILL.md")).unwrap(), "mine");
        assert!(installed(dir), "the kept file keeps its record");

        // Restored to what poimen wrote: the next install updates it again.
        fs::write(dir.join("b/SKILL.md"), "one").unwrap();
        assert_eq!(actions(&install(dir, &v2).unwrap())[1], Action::Update);
        uninstall(dir).unwrap();
        assert!(!installed(dir));
        assert!(!dir.join("b").exists());
    }

    #[test]
    fn a_file_poimen_never_wrote_is_not_overwritten() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fs::create_dir(dir.join("a")).unwrap();
        fs::write(dir.join("a/SKILL.md"), "user").unwrap();
        let o = install(dir, &[stub("a/SKILL.md", "stub")]).unwrap();
        assert!(matches!(o[0].action, Action::Skip { .. }));
        assert_eq!(fs::read_to_string(dir.join("a/SKILL.md")).unwrap(), "user");
        assert!(!installed(dir));
    }

    #[test]
    fn a_directory_with_other_files_stays() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        install(dir, &[stub("a/SKILL.md", "x")]).unwrap();
        fs::write(dir.join("a/notes.md"), "n").unwrap();
        uninstall(dir).unwrap();
        assert!(!dir.join("a/SKILL.md").exists());
        assert!(dir.join("a/notes.md").exists());
    }

    #[test]
    fn uninstall_ignores_a_path_outside_the_directory_and_reports_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("skills");
        fs::create_dir(&dir).unwrap();
        let victim = tmp.path().join("victim");
        fs::write(&victim, "v").unwrap();
        let hash = sha256_hex("v");
        fs::write(
            dir.join(MANIFEST),
            format!(r#"{{"files": {{"../victim": "{hash}", "gone/SKILL.md": "{hash}"}}}}"#),
        )
        .unwrap();
        let o = uninstall(&dir).unwrap();
        assert!(matches!(o[0].action, Action::Skip { .. }));
        assert_eq!(o[1].action, Action::Missing);
        assert!(victim.exists());
        assert!(!installed(&dir));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_left_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("skills");
        fs::create_dir_all(dir.join("a")).unwrap();
        let target = tmp.path().join("target");
        fs::write(&target, "t").unwrap();
        std::os::unix::fs::symlink(&target, dir.join("a/SKILL.md")).unwrap();
        let o = install(&dir, &[stub("a/SKILL.md", "x")]).unwrap();
        assert!(matches!(o[0].action, Action::Skip { .. }));
        assert_eq!(fs::read_to_string(&target).unwrap(), "t");
    }

    #[test]
    fn outcomes_serialize_with_their_action() {
        let o = Outcome {
            path: "a".into(),
            action: Action::Skip { reason: "r".into() },
        };
        assert_eq!(
            serde_json::to_value(&o).unwrap(),
            serde_json::json!({"path": "a", "action": "skip", "reason": "r"})
        );
    }
}
