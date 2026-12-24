use super::*;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn every_source_of_a_profile_is_named_and_workflows_default_to_worktree() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let repo = dir.path().join("repo");
    let own = dir.path().join("own");
    std::fs::create_dir_all(&repo).unwrap();
    let init = crate::test_env::command("git", &home)
        .args(["init", "-q"])
        .current_dir(&repo)
        .status()
        .unwrap();
    assert!(init.success());
    write(
        &repo,
        ".agents/scripts/review.md",
        "---\ndescription: d\nsandbox: offline\n---\nPrompt.\n",
    );
    write(
        &repo,
        ".github/workflows/triage.md",
        "---\non:\n  schedule:\n    - cron: \"0 9 * * 1\"\nsandbox:\n  agent: awf\n---\nPrompt.\n",
    );
    write(
        &own,
        "tidy.md",
        "---\ndescription: d\nsandbox: none\n---\nPrompt.\n",
    );
    write(&own, "plain.md", "---\ndescription: d\n---\nPrompt.\n");
    write(
        &home,
        ".config/poimen/config.json",
        r#"{"triggers":{"workflowSandbox":{"/closed":{".github/workflows/a.md":"none"}}}}"#,
    );
    let config = serde_json::json!({"tasks": {"modes": [
        {"name": "agent", "worktree": true, "sandbox": "worktree"},
        {"name": "plain", "worktree": true},
    ]}});
    let modes = tasks::user_modes(&config, &mut Vec::new());

    let got = collect(
        &home,
        Some(&own),
        &[repo.display().to_string(), repo.display().to_string()],
        &modes,
        &BTreeMap::new(),
    );

    let uses: Vec<_> = got
        .uses
        .iter()
        .map(|u| (u.kind, u.name.as_str(), u.profile.as_str()))
        .collect();
    assert_eq!(
        uses,
        [
            ("mode", "agent", "worktree"),
            ("script", "tidy", "none"),
            ("script", "review", "offline"),
        ]
    );
    assert_eq!(got.uses[0].source, "your config");
    assert!(got.uses[1].source.starts_with("your script "));
    assert!(got.uses[2].source.starts_with("project script "));
    let workflows: Vec<_> = got
        .workflows
        .iter()
        .map(|w| (w.path.as_str(), w.profile.as_str()))
        .collect();
    assert!(workflows.contains(&(".github/workflows/a.md", "none")));
    assert!(workflows.contains(&(".github/workflows/triage.md", "worktree")));
    assert_eq!(workflows.len(), 2);
}
