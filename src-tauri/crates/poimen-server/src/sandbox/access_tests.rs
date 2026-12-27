//! The list of requests; the refusals with a server are in `tests/it/sandbox_access.rs`.

use super::*;

/// What decides about the user's machine or answers in the user's name.
#[test]
fn what_acts_for_the_user_is_refused() {
    for method in [
        "terminal.report_sandbox",
        "sandbox.allow",
        "run.command",
        "file.write",
        "server.shutdown",
        "agent.confirm_answer",
        "agent.grant_answer",
        "agent.worktree_rule_answer",
        "agent.answer",
        "limits.release",
        "terminal.set_account",
        "terminal.verify",
        "space.apply_layout",
        "tab.split",
        "tab.create",
        "worktree.cleanup",
        "repo.clone",
        "schedule.set",
        "pr_watch.set",
        "pr_watch.list",
        "pr_watch.ack",
        "scripts.read",
        "device.list",
        "a.new_method",
    ] {
        assert_eq!(rule(method), None, "{method}");
    }
}

#[test]
fn a_link_in_the_worktree_leads_to_no_other_directory() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    for name in ["root/sub", "made", "other"] {
        std::fs::create_dir_all(base.join(name)).unwrap();
    }
    let access = Access {
        root: base.join("root"),
        worktrees: vec![base.join("made")],
        ..Access::default()
    };
    let of = |name: &str| access.root_for(&base.join(name)).map(Path::to_owned);
    assert_eq!(of("root/sub"), Some(base.join("root")));
    assert_eq!(of("made"), Some(base.join("made")));
    assert_eq!(of("other"), None);
    assert_eq!(of("root/../other"), None);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(base.join("other"), base.join("root/link")).unwrap();
        assert_eq!(of("root/link"), None);
    }
}
