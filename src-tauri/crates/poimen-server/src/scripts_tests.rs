use super::*;

const VALID: &str =
    "---\nname: review\ndescription: Review it\nharness: claude\n---\nReview {file}\n";

fn new_repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::create_dir_all(dir.path().join(PROJECT_SCRIPTS)).unwrap();
    dir
}

#[test]
fn only_a_markdown_file_directly_in_the_script_directory_is_a_script_file() {
    let repo = new_repo();
    let root = repo.path();
    std::fs::write(root.join(PROJECT_SCRIPTS).join("a.md"), VALID).unwrap();
    std::fs::write(root.join("secret.md"), "x").unwrap();
    assert!(script_file(root, ".agents/scripts/a.md").is_ok());
    for path in [
        "secret.md",
        ".agents/scripts/../../secret.md",
        ".agents/scripts/sub/a.md",
        ".agents/scripts/a.txt",
        ".agents/scripts/",
        ".agents/scriptsa.md",
        "/etc/passwd",
        ".agents/scripts/..\\..\\secret.md",
    ] {
        let (code, _) = script_file(root, path).unwrap_err();
        assert_eq!(code, ErrorCode::InvalidParams, "{path}");
    }
}

#[cfg(unix)]
#[test]
fn a_link_that_leaves_the_script_directory_is_refused() {
    let repo = new_repo();
    let root = repo.path();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("x.md"), VALID).unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("x.md"),
        root.join(PROJECT_SCRIPTS).join("x.md"),
    )
    .unwrap();
    assert!(script_file(root, ".agents/scripts/x.md").is_err());

    // A script directory that is itself a link out of the repository.
    let other = new_repo();
    std::fs::remove_dir(other.path().join(PROJECT_SCRIPTS)).unwrap();
    std::os::unix::fs::symlink(outside.path(), other.path().join(PROJECT_SCRIPTS)).unwrap();
    assert!(script_file(other.path(), ".agents/scripts/x.md").is_err());
}

#[test]
fn the_listing_has_valid_and_invalid_scripts_with_their_hash() {
    let repo = new_repo();
    let root = repo.path();
    let scripts = root.join(PROJECT_SCRIPTS);
    std::fs::write(scripts.join("a.md"), VALID).unwrap();
    std::fs::write(scripts.join("b.md"), "no frontmatter").unwrap();
    std::fs::write(scripts.join("notes.txt"), "not a script").unwrap();
    let list = listing(root);
    assert!(list.dir_exists);
    assert_eq!(list.root, text(root));
    assert_eq!(list.scripts.len(), 2);
    let a = &list.scripts[0];
    assert_eq!(a.path, ".agents/scripts/a.md");
    assert_eq!(a.name, "review");
    assert_eq!(a.description.as_deref(), Some("Review it"));
    assert_eq!(a.harness.as_deref(), Some("claude"));
    assert_eq!(a.sha256, sha256_hex(VALID));
    assert!(a.errors.is_empty() && a.uses_file && !a.uses_selection);
    let b = &list.scripts[1];
    assert_eq!(b.file_name, "b.md");
    assert!(!b.errors.is_empty());

    let empty = tempfile::tempdir().unwrap();
    let none = listing(empty.path());
    assert!(!none.dir_exists && none.scripts.is_empty() && none.errors.is_empty());
}

/// The worked example of the scripts guide (site/guide/scripts.md) parses with the app's parser,
/// with no errors, so the guide's example stays a valid script.
#[test]
fn the_cleanup_merged_branches_example_parses() {
    let text = include_str!("../../../../site/public/examples/scripts/cleanup-merged-branches.md");
    let script = agent_scripts::format::parse(Path::new("cleanup-merged-branches.md"), text)
        .expect("the example is a valid script");
    assert_eq!(script.name, "cleanup-merged-branches");
    assert_eq!(script.harness, "claude");
    assert_eq!(script.model.as_deref(), Some("sonnet"));
    assert_eq!(
        script.tools,
        [
            "Bash(git-cleanup-merged:*)",
            "Bash(git-cleanup-merged inspect:*)"
        ]
    );
    assert_eq!(script.timeout, std::time::Duration::from_secs(45 * 60));
    assert_eq!(
        script.inputs.keys().map(String::as_str).collect::<Vec<_>>(),
        ["mode", "org", "root"]
    );
    assert!(script.warnings.is_empty());
}

const TRIAGE: &str = "---\non:\n  issues:\n    types: [opened]\nengine: claude\nnetwork: defaults\nsafe-outputs:\n  add-labels:\n---\nTriage #${{ github.event.issue.number }}.\n";
const SUMMARY: &str =
    "---\non:\n  workflow_dispatch:\nengine: claude\n---\nSummarize the README.\n";

#[test]
fn the_listing_has_the_gh_aw_workflows_after_the_scripts_and_skips_plain_markdown() {
    let repo = new_repo();
    let root = repo.path();
    std::fs::write(root.join(PROJECT_SCRIPTS).join("review.md"), VALID).unwrap();
    let workflows = root.join(GH_AW_WORKFLOWS);
    std::fs::create_dir_all(&workflows).unwrap();
    std::fs::write(workflows.join("triage.md"), TRIAGE).unwrap();
    std::fs::write(workflows.join("summary.md"), SUMMARY).unwrap();
    std::fs::write(workflows.join("README.md"), "# Workflows\n").unwrap();
    std::fs::write(workflows.join("ci.yml"), "on: push\n").unwrap();

    let list = listing(root);
    let paths: Vec<&str> = list.scripts.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            ".agents/scripts/review.md",
            ".github/workflows/summary.md",
            ".github/workflows/triage.md"
        ]
    );
    let review = &list.scripts[0];
    assert!(!review.gh_aw && !review.needs_event && review.notices.is_empty());

    let summary = &list.scripts[1];
    assert!(summary.gh_aw && summary.errors.is_empty() && !summary.needs_event);
    assert_eq!(
        summary.notices,
        ["Runs locally: no network firewall and no threat detection of GitHub Agentic Workflows"]
    );

    let triage = &list.scripts[2];
    assert!(triage.gh_aw && triage.needs_event, "{triage:?}");
    assert_eq!(triage.harness.as_deref(), Some("claude"));
    assert!(
        triage.notices[0].starts_with("network:"),
        "{:?}",
        triage.notices
    );
    assert_eq!(
        triage.notices[triage.notices.len() - 2..],
        [
            "safe-outputs: not collected yet; the run gets no safe-output tools and writes nothing to GitHub",
            "on: events of GitHub start runs only for a space of this machine",
        ]
    );
}

#[test]
fn a_workflow_file_is_a_script_file_and_other_files_of_github_are_not() {
    let repo = new_repo();
    let root = repo.path();
    let workflows = root.join(GH_AW_WORKFLOWS);
    std::fs::create_dir_all(&workflows).unwrap();
    std::fs::write(workflows.join("triage.md"), TRIAGE).unwrap();
    std::fs::write(root.join(".github").join("CODEOWNERS.md"), "x").unwrap();
    assert!(script_file(root, ".github/workflows/triage.md").is_ok());
    for path in [
        ".github/CODEOWNERS.md",
        ".github/workflows/../CODEOWNERS.md",
        ".github/workflows/ci.yml",
    ] {
        assert!(script_file(root, path).is_err(), "{path}");
    }
}
