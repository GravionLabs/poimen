//! Which repositories of the spaces have gh-aw workflows; `poimen_core::gh_aw_runs` reads their
//! runs.

use std::path::Path;

use poimen_core::gh_aw_runs::{self, CloudRuns, Details, Target, Workflow};
use poimen_core::github::{self, Client, Repo, Runner};

/// The engine the workflow's `.md` names, also for a file that does not run locally.
fn engine_of(root: &Path, name: &str) -> Option<String> {
    let file = root.join(".github/workflows").join(format!("{name}.md"));
    let text = std::fs::read_to_string(&file).ok()?;
    match agent_scripts::gh_aw::parse(&file, &text) {
        Ok(script) => Some(script.harness),
        Err(invalid) => invalid.harness,
    }
}

/// One target per repository: the worktrees of a repository add their workflows to it. A
/// directory without a gh-aw workflow costs no `gh` call.
fn targets(dirs: &[String], repo_of: impl Fn(&Path) -> Option<Repo>) -> Vec<Target> {
    let mut targets: Vec<Target> = Vec::new();
    for dir in dirs {
        let root = poimen_core::git::toplevel(dir).unwrap_or_else(|| dir.clone());
        let path = Path::new(&root);
        let names = gh_aw_runs::workflows(path);
        if names.is_empty() {
            continue;
        }
        let Some(repo) = repo_of(path) else {
            continue;
        };
        let workflows = names.into_iter().map(|name| Workflow {
            engine: engine_of(path, &name),
            name,
        });
        match targets.iter_mut().find(|t| t.repo == repo) {
            Some(target) => {
                for workflow in workflows {
                    if !target.workflows.iter().any(|w| w.name == workflow.name) {
                        target.workflows.push(workflow);
                    }
                }
            }
            None => targets.push(Target {
                repo,
                root: root.clone(),
                workflows: workflows.collect(),
            }),
        }
    }
    targets
}

pub fn load<R: Runner>(client: &Client<R>, details: &Details, dirs: &[String]) -> CloudRuns {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    gh_aw_runs::poll(client, details, &targets(dirs, github::repo_of), now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_repositories_with_a_gh_aw_workflow_are_targets_with_their_engine() {
        let dir = tempfile::tempdir().unwrap();
        let write = |repo: &str, file: &str, text: &str| {
            let workflows = dir.path().join(repo).join(".github/workflows");
            std::fs::create_dir_all(&workflows).unwrap();
            std::fs::write(workflows.join(file), text).unwrap();
        };
        let md = "---\non: workflow_dispatch\nengine: copilot\n---\nTriage.\n";
        write("a", "triage.md", md);
        write("a", "triage.lock.yml", "");
        // Not compiled, and a plain Actions workflow.
        write("a", "draft.md", md);
        write("a", "ci.yml", "");
        write("b", "ci.yml", "");

        let path = |repo: &str| dir.path().join(repo).to_string_lossy().into_owned();
        let asked = std::cell::RefCell::new(Vec::new());
        let found = targets(&[path("a"), path("b"), path("a")], |root| {
            asked.borrow_mut().push(root.to_owned());
            Some(Repo::github_com("o", "r"))
        });

        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].workflows,
            [Workflow {
                name: "triage".into(),
                engine: Some("copilot".into()),
            }]
        );
        // `b` has no gh-aw workflow, so its remote is not even asked.
        assert_eq!(asked.borrow().len(), 2);
    }
}
