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
    let name = |n: &str| Some(json!(n));
    assert_eq!(
        of_script(Worktree, name("none").as_ref(), true),
        Ok(Worktree)
    );
    assert_eq!(of_script(Worktree, name("none").as_ref(), false), Ok(Off));
    assert_eq!(of_script(Off, name("offline").as_ref(), true), Ok(Offline));
    assert_eq!(of_script(Worktree, None, true), Ok(Worktree));
    assert!(of_script(Off, name("strict").as_ref(), true).is_err());
    assert!(of_script(Off, Some(&json!([1])), true).is_err());
}

#[test]
fn a_script_naming_secrets_is_refused_in_a_repository_and_out_of_one() {
    let declared = json!({"secrets": [{
        "reference": "op://v/i/f", "hosts": ["api.example.com"], "env": "TOKEN"
    }]});
    for in_repository in [true, false] {
        let why = of_script(Off, Some(&declared), in_repository).unwrap_err();
        assert_eq!(
            why,
            "sandbox.secrets: secrets are named in the user's config.json only, not in a repository"
        );
    }
}

#[test]
fn a_project_file_naming_secrets_is_refused() {
    let text = r#"{"sandbox": {"secrets": [
        {"reference": "op://v/i/f", "hosts": ["api.example.com"], "env": "TOKEN"}
    ]}}"#;
    let loaded = crate::project::parse("/r/.poimen/config.json", text, "linux");
    assert_eq!(
        loaded.warnings,
        [
            "/r/.poimen/config.json: sandbox.secrets: secrets are named in the user's config.json \
          only, not in a repository; ignored"
        ]
    );
}

#[test]
fn settings_keep_the_valid_secrets() {
    let mut warnings = Vec::new();
    let config = json!({"sandbox": {"secrets": [
        {"reference": "op://Work/GitHub/token", "hosts": ["API.github.com", "*.ghe.example.com",
            "api.github.com"], "env": "GH_TOKEN"},
        {"reference": "op://Work/npm/section/token", "hosts": ["registry.npmjs.org"],
            "env": "_NPM_TOKEN2"},
    ]}});
    let got = parse(&config, &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        got.secrets,
        [
            Secret {
                reference: "op://Work/GitHub/token".into(),
                hosts: vec!["api.github.com".into(), "*.ghe.example.com".into()],
                env: "GH_TOKEN".into(),
            },
            Secret {
                reference: "op://Work/npm/section/token".into(),
                hosts: vec!["registry.npmjs.org".into()],
                env: "_NPM_TOKEN2".into(),
            },
        ]
    );
    // Without the key: none.
    assert!(
        parse(&json!({"sandbox": {}}), &mut warnings)
            .secrets
            .is_empty()
    );
}

#[test]
fn a_secret_is_refused_with_the_field_named() {
    let ok = json!({"reference": "op://v/i/f", "hosts": ["a.example.com"], "env": "A"});
    let with = |key: &str, value: serde_json::Value| {
        let mut entry = ok.clone();
        entry["env"] = json!("B");
        entry[key] = value;
        entry
    };
    for (entry, field) in [
        (with("hosts", json!([])), "sandbox.secrets[1].hosts"),
        (with("hosts", json!(null)), "sandbox.secrets[1].hosts"),
        (with("hosts", json!(["nodot"])), "sandbox.secrets[1].hosts"),
        (
            with("hosts", json!(["a.example.com:443"])),
            "sandbox.secrets[1].hosts",
        ),
        (
            with("reference", json!("op://v/i")),
            "sandbox.secrets[1].reference",
        ),
        (
            with("reference", json!("op://v//f")),
            "sandbox.secrets[1].reference",
        ),
        (
            with("reference", json!("op://a/b/c/d/e")),
            "sandbox.secrets[1].reference",
        ),
        (
            with("reference", json!("https://v/i/f")),
            "sandbox.secrets[1].reference",
        ),
        (with("env", json!("1A")), "sandbox.secrets[1].env"),
        (with("env", json!("A-B")), "sandbox.secrets[1].env"),
        // The same variable as the first secret.
        (with("env", json!("A")), "sandbox.secrets[1].env"),
        (json!("op://v/i/f"), "sandbox.secrets[1]"),
    ] {
        let mut warnings = Vec::new();
        let config = json!({"sandbox": {"secrets": [ok, entry]}});
        let got = parse(&config, &mut warnings);
        assert_eq!(got.secrets.len(), 1, "{entry}");
        assert_eq!(got.secrets[0].reference, "op://v/i/f");
        assert_eq!(warnings.len(), 1, "{entry}: {warnings:?}");
        assert!(warnings[0].starts_with(field), "{entry}: {warnings:?}");
    }
    let mut warnings = Vec::new();
    let config = json!({"sandbox": {"secrets": {"reference": "op://v/i/f"}}});
    assert!(parse(&config, &mut warnings).secrets.is_empty());
    assert_eq!(warnings, ["sandbox.secrets must be a list; ignored"]);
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
