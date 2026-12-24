//! What an agent in a multi-repo task reaches (#1438, ADR 0029): the task record of a directory
//! (`.poimen-task.json` of the task folder that holds it), the worktrees an agent started there
//! must be given with `addDirArgs` (those not under its cwd) and the text that names the
//! repositories in the first prompt (`{repos}` of `TaskVars`). A directory outside a task folder
//! has no record: an agent there starts exactly as before.

use std::path::{Path, PathBuf};

use crate::harness::Reach;
use crate::multi_task::{TASK_FILE, TaskRecord};

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// The task record of the task folder `dir` is in (`dir` itself or an ancestor). A record whose
/// `folder` is not the directory it was found in (a copied file) is not this task's and is
/// skipped; an unreadable or malformed one too.
pub fn find_record(dir: &Path) -> Option<TaskRecord> {
    let dir = canonical(dir);
    dir.ancestors().find_map(|d| {
        let text = std::fs::read_to_string(d.join(TASK_FILE)).ok()?;
        let record: TaskRecord = serde_json::from_str(&text).ok()?;
        (canonical(Path::new(&record.folder)) == d).then_some(record)
    })
}

/// The reach of an agent started in `cwd`: the worktrees of its task, none outside a task.
pub fn reach_of(cwd: &Path) -> Reach {
    match find_record(cwd) {
        Some(record) => Reach {
            cwd: canonical(cwd),
            worktrees: record
                .repos
                .iter()
                .map(|r| canonical(Path::new(&r.path)))
                .collect(),
        },
        None => Reach::default(),
    }
}

/// The value of `{repos}`: a paragraph naming the task folder and each repository with its
/// worktree, led by a blank line so it can follow a prompt; empty without repositories, so a
/// prompt of a single-repository space is unchanged.
pub fn repos_text(record: &TaskRecord) -> String {
    if record.repos.is_empty() {
        return String::new();
    }
    let mut out = format!(
        "\n\nThis task spans {} repositories in {}, one git worktree each on branch {}:",
        record.repos.len(),
        record.folder,
        record.branch
    );
    for r in &record.repos {
        out.push_str(&format!("\n- {}/{}: {}", r.owner, r.repo, r.path));
    }
    out
}

/// `{repos}` of a task started from `dir`: `repos_text` of its task record, empty outside a task.
pub fn repos_of(dir: &Path) -> String {
    find_record(dir)
        .map(|record| repos_text(&record))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::multi_task::TaskRepo;

    fn record(folder: &Path) -> TaskRecord {
        let repo = |owner: &str, name: &str| TaskRepo {
            owner: owner.into(),
            repo: name.into(),
            path: folder.join(name).display().to_string(),
            branch: "feat/x".into(),
            base: "main".into(),
        };
        TaskRecord {
            name: "x".into(),
            folder: folder.display().to_string(),
            branch: "feat/x".into(),
            repos: vec![repo("o", "api"), repo("o", "app")],
        }
    }

    fn task() -> (tempfile::TempDir, PathBuf, TaskRecord) {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().canonicalize().unwrap().join("task");
        let rec = record(&folder);
        for r in &rec.repos {
            std::fs::create_dir_all(&r.path).unwrap();
        }
        let text = serde_json::to_string(&rec).unwrap();
        std::fs::write(folder.join(TASK_FILE), text).unwrap();
        (tmp, folder, rec)
    }

    #[test]
    fn the_record_is_found_from_the_folder_and_from_a_worktree_in_it() {
        let (_tmp, folder, rec) = task();
        assert_eq!(find_record(&folder), Some(rec.clone()));
        assert_eq!(find_record(&folder.join("api")), Some(rec));
        assert_eq!(find_record(folder.parent().unwrap()), None);
    }

    #[test]
    fn a_record_of_another_folder_is_not_this_tasks() {
        let (_tmp, folder, _) = task();
        let copy = folder.parent().unwrap().join("copy");
        std::fs::create_dir_all(&copy).unwrap();
        std::fs::copy(folder.join(TASK_FILE), copy.join(TASK_FILE)).unwrap();
        assert_eq!(find_record(&copy), None);
        std::fs::write(folder.join(TASK_FILE), "{").unwrap();
        assert_eq!(find_record(&folder), None);
    }

    #[test]
    fn the_reach_holds_the_worktrees_and_the_folder_adds_none() {
        let (_tmp, folder, _) = task();
        assert!(reach_of(&folder).outside().is_empty());
        let in_api = reach_of(&folder.join("api"));
        assert_eq!(in_api.outside(), [folder.join("app").as_path()]);
        let plain = tempfile::tempdir().unwrap();
        assert_eq!(reach_of(plain.path()), Reach::default());
    }

    #[test]
    fn the_text_names_each_repository_and_is_empty_without_one() {
        let folder = Path::new("/t/task");
        let rec = record(folder);
        let path = |name: &str| folder.join(name).display().to_string();
        assert_eq!(
            repos_text(&rec),
            format!(
                "\n\nThis task spans 2 repositories in /t/task, one git worktree each on branch \
                 feat/x:\n- o/api: {}\n- o/app: {}",
                path("api"),
                path("app")
            )
        );
        let none = TaskRecord {
            repos: Vec::new(),
            ..rec
        };
        assert_eq!(repos_text(&none), "");
    }

    #[test]
    fn the_first_prompt_names_the_repositories_through_repos() {
        use crate::harness::default_harnesses;
        use crate::tasks::{TaskModes, TaskVars, expand_mode};
        let modes = TaskModes::default();
        let agent = modes.modes.iter().find(|m| m.name == "agent").unwrap();
        let argv = |vars: TaskVars| {
            expand_mode(
                agent,
                &modes.worktree_dir,
                vars,
                &default_harnesses(),
                crate::typed_line::Shell::Posix,
            )
            .unwrap()
            .command
            .argv()
        };
        let single = argv(TaskVars::new(7, "t", "u", "r"));
        assert_eq!(single, ["claude", "Work on GitHub issue #7: t (u)"]);
        let mut vars = TaskVars::new(7, "t", "u", "r");
        let folder = Path::new("/t/task");
        vars.repos = repos_text(&record(folder));
        let multi = argv(vars);
        assert_eq!(multi.len(), 2);
        assert!(multi[1].starts_with("Work on GitHub issue #7: t (u)\n\nThis task spans 2"));
        let last = format!("- o/app: {}", folder.join("app").display());
        assert!(multi[1].ends_with(&last), "{}", multi[1]);
    }
}
