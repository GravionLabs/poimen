//! What sandboxed processes may write, kept after they ended: a repository they wrote can name
//! programs in its configuration, which git would start outside the sandbox. The sandbox engine
//! records a start with [`record`]. Who starts something in a repository reads the [`Records`] with
//! [`load_from`] or [`load`] and passes them on: [`crate::git_command`] and [`could_write`] decide
//! with what they are given.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::paths::canonical;
use crate::trust::sha256_hex;

/// The directory of the records inside the sandbox settings directory.
const DIR: &str = "roots";
/// How deep below a worktree existing repositories are looked for at its first start.
const DEPTH: usize = 4;
/// Directories looked at below one worktree at most.
const MAX_DIRS: usize = 5_000;

/// What the recorded starts could write.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Roots {
    /// Git directories whose `config` and `hooks` no sandboxed process could write.
    pub common: Vec<PathBuf>,
    /// Everything a sandboxed process could write.
    pub write: Vec<PathBuf>,
}

/// The records as they were read, or why they could not be read. Whoever decides with them keeps
/// the error: it means that nothing is trusted, never that there are no records.
pub type Records = Result<Roots, String>;

#[derive(Serialize, Deserialize)]
struct Record {
    /// The record goes with it.
    worktree: PathBuf,
    #[serde(flatten)]
    roots: Roots,
    /// Files that were not there and that git never makes there: one that is there now came from
    /// a sandboxed process.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    absent: Vec<PathBuf>,
}

impl Roots {
    pub fn is_empty(&self) -> bool {
        self.write.is_empty()
    }

    /// Whether a sandboxed process could write the canonical `path`.
    pub fn writable(&self, path: &Path) -> bool {
        self.write.iter().any(|w| path.starts_with(w))
    }

    /// Whether the configuration of the canonical git directory `common` is the user's.
    pub fn trusted(&self, common: &Path) -> bool {
        self.common.iter().any(|c| c == common) || !self.writable(common)
    }

    fn add(&mut self, other: Roots) {
        for (list, new) in [
            (&mut self.common, other.common),
            (&mut self.write, other.write),
        ] {
            for path in new {
                if !list.contains(&path) {
                    list.push(path);
                }
            }
        }
    }
}

/// The git directories a start in `worktree` may trust: `common` (its repository's) and the
/// repositories and submodules already there. One that an earlier sandboxed process could have
/// made is left out.
pub fn trusted_repositories(known: &Roots, worktree: &Path, common: Option<&Path>) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = common.map(canonical).into_iter().collect();
    let mut left = MAX_DIRS;
    let worktree = canonical(worktree);
    repositories(&worktree, 0, &mut left, &mut found);
    for i in 0..found.len() {
        let modules = found[i].join("modules");
        submodules(&modules, 0, &mut left, &mut found);
    }
    let mut out: Vec<PathBuf> = Vec::new();
    for dir in found {
        if known.trusted(&dir) && !out.contains(&dir) {
            out.push(dir);
        }
    }
    out
}

fn children(dir: &Path, left: &mut usize) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let dirs = entries.filter(|e| e.file_type().is_ok_and(|t| t.is_dir()));
    let dirs: Vec<PathBuf> = dirs.take(*left).map(|e| e.path()).collect();
    *left -= dirs.len();
    dirs
}

fn repositories(dir: &Path, depth: usize, left: &mut usize, out: &mut Vec<PathBuf>) {
    let own = dir.join(".git");
    if own.is_dir() {
        out.push(canonical(&own));
    }
    if depth == DEPTH {
        return;
    }
    for child in children(dir, left) {
        let skipped = |n: &std::ffi::OsStr| n == ".git" || n == "node_modules" || n == "target";
        if !child.file_name().is_some_and(skipped) {
            repositories(&child, depth + 1, left, out);
        }
    }
}

/// The git directories below `modules`; a submodule's name may hold `/`.
fn submodules(modules: &Path, depth: usize, left: &mut usize, out: &mut Vec<PathBuf>) {
    if depth == DEPTH {
        return;
    }
    for child in children(modules, left) {
        if child.join("HEAD").is_file() {
            submodules(&child.join("modules"), depth + 1, left, out);
            out.push(canonical(&child));
        } else {
            submodules(&child, depth + 1, left, out);
        }
    }
}

/// Records what a start in `worktree` may write, on top of its earlier starts, in the settings
/// directory `dir`, which no sandboxed process writes. Of a worktree that is gone only its git
/// directory stays recorded, as long as that is there. `absent` are files that are not there and
/// that git never makes there; [`remove_added`] removes them.
pub fn record(
    dir: &Path,
    worktree: &Path,
    new: Roots,
    mut absent: Vec<PathBuf>,
) -> std::io::Result<()> {
    let dir = dir.join(DIR);
    std::fs::create_dir_all(&dir)?;
    let mut roots = Roots::default();
    for (file, old) in read(&dir)? {
        if old.worktree == worktree {
            roots.add(old.roots);
            absent.extend(old.absent);
        } else if matches!(old.worktree.try_exists(), Ok(false)) {
            keep_repositories(&dir, &old)?;
            let _ = std::fs::remove_file(file);
        }
    }
    absent.sort();
    absent.dedup();
    roots.add(Roots {
        common: new.common,
        write: new.write.iter().map(|p| canonical(p)).collect(),
    });
    write(
        &dir,
        &Record {
            worktree: worktree.to_owned(),
            roots,
            absent,
        },
    )
}

/// A record per git directory of `gone` that is still there, by the name of that directory, so
/// two starts at once write the same.
fn keep_repositories(dir: &Path, gone: &Record) -> std::io::Result<()> {
    for common in &gone.roots.common {
        if !gone.roots.writable(common) || !common.is_dir() {
            continue;
        }
        let absent = gone.absent.iter().filter(|file| file.starts_with(common));
        write(
            dir,
            &Record {
                worktree: common.clone(),
                roots: Roots {
                    common: vec![common.clone()],
                    write: vec![common.clone()],
                },
                absent: absent.cloned().collect(),
            },
        )?;
    }
    Ok(())
}

fn write(dir: &Path, record: &Record) -> std::io::Result<()> {
    let name = &sha256_hex(record.worktree.to_string_lossy().as_bytes())[..16];
    let file = tempfile_in(dir, &serde_json::to_vec(record)?)?;
    std::fs::rename(file, dir.join(format!("{name}.json")))
}

/// Removes the files sandboxed processes added where none was ([`record`]) and returns them. At
/// the end of each sandbox, and before the next start and at the server's start for one that did
/// not end in order.
pub fn remove_added(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let records = read(&dir.join(DIR))?;
    let absent = records.into_iter().flat_map(|(_, record)| record.absent);
    Ok(absent
        .filter(|file| std::fs::remove_file(file).is_ok())
        .collect())
}

fn tempfile_in(dir: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let file = dir.join(format!("{}-{n}.tmp", std::process::id()));
    std::fs::write(&file, bytes)?;
    Ok(file)
}

fn read(dir: &Path) -> std::io::Result<Vec<(PathBuf, Record)>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut records = Vec::new();
    for entry in entries {
        let file = entry?.path();
        if file.extension().is_none_or(|e| e != "json") {
            continue;
        }
        match std::fs::read(&file) {
            Ok(bytes) => records.push((file, serde_json::from_slice(&bytes)?)),
            // Pruned by another start meanwhile.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(records)
}

/// What the starts recorded in the settings directory `dir` could write. A record that cannot be
/// read is an error: without it a git call would trust too much.
pub fn load_from(dir: &Path) -> Records {
    let dir = dir.join(DIR);
    let records = read(&dir).map_err(|e| format!("{} cannot be read: {e}", dir.display()))?;
    let mut roots = Roots::default();
    for (_, record) in records {
        roots.add(record.roots);
    }
    Ok(roots)
}

/// Why the teardown of a worktree a sandboxed agent could write does not run: the trust is in the
/// command, not in the files it starts.
pub const TEARDOWN_NOT_RUN: &str = "its teardown did not run, because a sandboxed agent could \
    change the files it uses: look at them, run the teardown yourself and remove the worktree";

/// Whether a sandboxed process could write the files in `dir`; also when the records cannot be
/// read, because then nobody can tell.
pub fn could_write(records: &Records, dir: &Path) -> bool {
    records
        .as_ref()
        .map_or(true, |roots| roots.writable(&canonical(dir)))
}

/// What the sandboxed processes of this user could write, for a caller that works for the user as
/// a whole. The server has a directory of its own and gives it to [`load_from`].
///
/// With the feature `empty-sandbox-records`, which only `[dev-dependencies]` switch on, a debug
/// build finds no records: the repositories of the tests lie in the temp directory, which the
/// developer's own sandboxes may write.
pub fn load() -> Records {
    if cfg!(all(debug_assertions, feature = "empty-sandbox-records")) {
        return Ok(Roots::default());
    }
    load_from(&poimen_protocol::files::state_file_path().with_file_name("sandbox"))
}

/// The records of a test in which no sandbox ran.
#[cfg(test)]
pub(crate) static NONE: Records = Ok(Roots {
    common: Vec::new(),
    write: Vec::new(),
});

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    #[test]
    fn a_sandbox_could_write_what_is_recorded_and_everything_when_nobody_can_tell() {
        let dir = TestDir::new("poimen-sandbox-roots-");
        let root = dir.canonicalize().unwrap();
        let settings = root.join("settings");
        let (inside, outside) = (root.join("wt/src"), root.join("wt2"));
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let roots = Roots {
            common: Vec::new(),
            write: vec![root.join("wt")],
        };
        assert!(!could_write(&load_from(&settings), &inside));
        record(&settings, &root.join("wt"), roots, Vec::new()).unwrap();
        let records = load_from(&settings);
        assert!(could_write(&records, &inside));
        assert!(!could_write(&records, &outside));

        std::fs::write(settings.join("roots/broken.json"), "{").unwrap();
        let unreadable = load_from(&settings);
        assert!(could_write(&unreadable, &inside));
        assert!(could_write(&unreadable, &outside));
    }

    #[test]
    fn the_repository_of_a_gone_worktree_stays_recorded_until_it_is_gone() {
        let dir = TestDir::new("poimen-sandbox-roots-");
        let root = dir.canonicalize().unwrap();
        let (settings, common) = (root.join("settings"), root.join("main/.git"));
        std::fs::create_dir_all(&common).unwrap();
        let start = |name: &str| {
            std::fs::create_dir_all(root.join(name)).unwrap();
            let roots = Roots {
                common: vec![common.clone()],
                write: vec![root.join(name), common.clone(), root.join("shared")],
            };
            record(&settings, &root.join(name), roots, Vec::new()).unwrap();
        };
        let other = |name: &str| {
            std::fs::create_dir_all(root.join(name)).unwrap();
            record(&settings, &root.join(name), Roots::default(), Vec::new()).unwrap();
            load_from(&settings).unwrap()
        };
        start("a");
        start("b");
        for name in ["a", "b"] {
            std::fs::remove_dir_all(root.join(name)).unwrap();
        }
        let kept = Roots {
            common: vec![common.clone()],
            write: vec![common.clone()],
        };
        assert_eq!(other("c"), kept);
        assert_eq!(other("d"), kept);
        std::fs::remove_dir_all(root.join("main")).unwrap();
        assert_eq!(other("e"), Roots::default());
    }

    #[test]
    fn a_file_added_where_none_was_is_removed_also_after_its_worktree_is_gone() {
        let dir = TestDir::new("poimen-sandbox-roots-");
        let root = dir.canonicalize().unwrap();
        let settings = root.join("settings");
        assert_eq!(remove_added(&settings).unwrap(), Vec::<PathBuf>::new());
        let (wt, common) = (root.join("wt"), root.join("main/.git"));
        let added = common.join("commondir");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::create_dir_all(&common).unwrap();
        let roots = Roots {
            common: vec![common.clone()],
            write: vec![common.clone()],
        };
        record(&settings, &wt, roots, vec![added.clone()]).unwrap();
        std::fs::remove_dir(&wt).unwrap();
        record(&settings, &root, Roots::default(), Vec::new()).unwrap();
        std::fs::write(&added, "x").unwrap();
        assert_eq!(remove_added(&settings).unwrap(), vec![added.clone()]);
        assert!(!added.exists());
    }
}
