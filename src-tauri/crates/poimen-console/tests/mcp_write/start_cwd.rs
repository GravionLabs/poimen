//! `start_agent` with `cwd` (#1771): a directory inside the target space, so a space on a root
//! folder starts agents in the repositories below it without a confirmation.

use super::*;

#[test]
fn a_cwd_below_the_own_space_starts_there_without_asking() {
    let f = fixture("cwd");
    let home = sleeper_home(&f);
    std::fs::create_dir_all(f.dir.join("work").join("repo")).unwrap();
    let repo = f.dir.join("work").join("repo").canonicalize().unwrap();
    // No app is subscribed: a start that asked would be refused.
    agent_appears(&f.client, Some(&f.own_space), "in-repo");
    let r = call(
        &f.client,
        &env(Some(&f.caller), Some(home), WAIT),
        "start_agent",
        json!({"harness": "sleeper", "name": "in-repo", "cwd": repo.display().to_string()}),
    );
    assert_eq!(r["isError"], Value::Null, "{r}");
    let terminals = f.client.list_terminals(None).unwrap();
    let started = terminals.iter().find(|t| t.name == "in-repo").unwrap();
    assert_eq!(started.space_id, f.own_space);
    assert_eq!(started.cwd, repo.display().to_string());
}

#[test]
fn a_cwd_outside_the_space_or_with_a_worktree_starts_nothing() {
    let f = fixture("cwd-out");
    let home = sleeper_home(&f);
    let before = f.client.list_terminals(None).unwrap().len();
    let other = f.dir.join("other").canonicalize().unwrap();
    let up = format!("{}/../other", f.dir.join("work").display());
    for args in [
        json!({"harness": "sleeper", "cwd": other.display().to_string()}),
        json!({"harness": "sleeper", "cwd": up}),
        json!({"harness": "sleeper", "cwd": "relative"}),
        json!({"harness": "sleeper", "cwd": other.display().to_string(), "worktree": {"branch": "b"}}),
    ] {
        let r = call(
            &f.client,
            &env(Some(&f.caller), Some(home.clone()), WAIT),
            "start_agent",
            args.clone(),
        );
        assert_eq!(r["isError"], true, "{args}: {r}");
    }
    assert!(
        text(&call(
            &f.client,
            &env(Some(&f.caller), Some(home), WAIT),
            "start_agent",
            json!({"harness": "sleeper", "cwd": other.display().to_string()}),
        ))
        .contains("outside the directory")
    );
    assert_eq!(f.client.list_terminals(None).unwrap().len(), before);
}
