use serde_json::json;

use super::*;
use Profile::{None as Off, Offline, Worktree};

#[test]
fn the_users_own_choice_replaces_the_default_in_both_directions() {
    assert_eq!(resolve(Worktree, None, None), Worktree);
    assert_eq!(resolve(Worktree, Some(Off), None), Off);
    assert_eq!(resolve(Off, Some(Offline), None), Offline);
}

#[test]
fn a_repository_only_tightens() {
    for default in [Off, Worktree, Offline] {
        for own in [None, Some(Off), Some(Worktree), Some(Offline)] {
            let chosen = resolve(default, own, None);
            for repo in [Off, Worktree, Offline] {
                let got = resolve(default, own, Some(repo));
                assert!(got >= chosen && got >= repo, "{default:?} {own:?} {repo:?}");
                assert_eq!(got, chosen.max(repo));
            }
        }
    }
}

#[test]
fn settings_without_the_key_give_none_and_no_hosts() {
    let mut warnings = Vec::new();
    assert_eq!(parse(&json!({}), &mut warnings), Settings::default());
    assert_eq!(Settings::default().profile, Off);
    assert!(warnings.is_empty());
}

#[test]
fn settings_keep_the_profile_and_the_valid_hosts() {
    let mut warnings = Vec::new();
    let config = json!({"sandbox": {"profile": "worktree", "hosts": [
        "GHES.example.com", "*.jfrog.io", "ghes.example.com", "https://x.com", "a b", "nodot", 3
    ]}});
    let got = parse(&config, &mut warnings);
    assert_eq!(got.profile, Worktree);
    assert_eq!(got.hosts, ["ghes.example.com", "*.jfrog.io"]);
    assert_eq!(warnings.len(), 4, "{warnings:?}");
}

#[test]
fn an_unknown_profile_or_shape_warns_and_keeps_the_default() {
    for bad in [
        json!({"sandbox": "worktree"}),
        json!({"sandbox": {"profile": "strict"}}),
    ] {
        let mut warnings = Vec::new();
        assert_eq!(parse(&bad, &mut warnings).profile, Off);
        assert_eq!(warnings.len(), 1, "{bad}");
    }
}

#[test]
fn none_leaves_the_line_unchanged_and_a_profile_prefixes_it() {
    assert_eq!(line_prefix(Off, "claude", &[]), "");
    assert_eq!(
        line_prefix(Worktree, "claude", &["a.example.com".into()]),
        "\"$POIMEN_SERVER\" sandbox-run --profile=worktree --harness=claude --allow-host=a.example.com -- "
    );
    // The host list is for `worktree`; a wildcard is quoted against the shell's globbing.
    assert_eq!(
        line_prefix(Offline, "claude", &["a.example.com".into()]),
        "\"$POIMEN_SERVER\" sandbox-run --profile=offline --harness=claude -- "
    );
    assert!(
        line_prefix(Worktree, "claude", &["*.jfrog.io".into()])
            .contains("'--allow-host=*.jfrog.io'")
    );
}

#[test]
fn a_harness_name_that_is_not_plain_is_left_out() {
    assert!(line_prefix(Worktree, "a; rm -rf /", &[]).contains("--harness=unknown "));
}

#[test]
fn a_script_of_a_repository_only_tightens_and_an_own_one_chooses() {
    assert_eq!(of_script(Worktree, Some("none"), true), Ok(Worktree));
    assert_eq!(of_script(Worktree, Some("none"), false), Ok(Off));
    assert_eq!(of_script(Off, Some("offline"), true), Ok(Offline));
    assert_eq!(of_script(Worktree, None, true), Ok(Worktree));
    assert!(of_script(Off, Some("strict"), true).is_err());
}

#[test]
fn a_program_terminal_runs_sandbox_run_through_a_shell_and_none_keeps_the_argv() {
    let argv = vec!["agent-scripts".to_owned(), "run".to_owned()];
    assert_eq!(wrap_argv(Off, "claude", &[], argv.clone()), argv);
    let got = wrap_argv(Offline, "claude", &[], argv);
    assert_eq!(
        got,
        [
            "sh",
            "-c",
            "exec \"$POIMEN_SERVER\" \"$@\"",
            "sh",
            "sandbox-run",
            "--profile=offline",
            "--harness=claude",
            "--",
            "agent-scripts",
            "run"
        ]
    );
}
