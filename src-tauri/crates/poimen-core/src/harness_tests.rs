//! Tests of `harness.rs` (kept beside it for the line-count ratchet).

use super::*;
use serde_json::json;

fn plain_argv(h: &Harness, model: Option<&str>, prompt: Option<&str>) -> Vec<String> {
    build_argv(h, model, prompt, &Reach::default())
}

fn plain_resume(h: &Harness, session: &str) -> Option<Vec<String>> {
    build_resume_argv(h, session, &Reach::default())
}

fn task_reach(cwd: &str) -> Reach {
    Reach {
        cwd: cwd.into(),
        worktrees: vec!["/t/task/api".into(), "/t/task/app".into()],
    }
}

#[test]
fn a_worktree_under_the_cwd_adds_no_directory() {
    // The task folder is the cwd (ADR 0029): every worktree is in reach already.
    for h in default_harnesses() {
        assert_eq!(
            build_argv(&h, None, Some("go"), &task_reach("/t/task")),
            plain_argv(&h, None, Some("go")),
            "{}",
            h.id
        );
    }
    let r = Reach {
        cwd: "/t/task/./".into(),
        worktrees: vec!["/t/task/api/../app".into()],
    };
    assert!(r.outside().is_empty());
}

#[test]
fn claude_and_copilot_add_each_worktree_outside_the_cwd_before_the_prompt() {
    let d = default_harnesses();
    let reach = task_reach("/t/task/api");
    assert_eq!(
        build_argv(&d[0], Some("opus"), Some("a b"), &reach),
        ["claude", "--model", "opus", "--add-dir=/t/task/app", "a b"]
    );
    assert_eq!(
        build_argv(&d[1], None, Some("a b"), &reach),
        ["copilot", "--add-dir=/t/task/app", "-i", "a b"]
    );
    let elsewhere = task_reach("/home/u");
    assert_eq!(
        build_argv(&d[0], None, None, &elsewhere),
        ["claude", "--add-dir=/t/task/api", "--add-dir=/t/task/app"]
    );
    assert_eq!(
        build_resume_argv(&d[0], "s1", &reach).unwrap(),
        ["claude", "--resume", "s1", "--add-dir=/t/task/app"]
    );
}

#[test]
fn opencode_cannot_add_a_directory() {
    let h = &default_harnesses()[2];
    assert!(h.add_dir_args.is_empty());
    assert_eq!(
        build_argv(h, None, Some("go"), &task_reach("/t/task/api")),
        ["opencode", "--prompt", "go"]
    );
}

#[test]
fn a_config_entry_sets_add_dir_args_and_a_spaced_dir_stays_one_element() {
    let (h, w) = resolved(json!({
        "other": {"command": ["other"], "addDirArgs": ["--dir", "{dir}"]},
        "bad": {"command": ["bad"], "addDirArgs": "x"}
    }));
    assert_eq!(w.len(), 1);
    let reach = Reach {
        cwd: "/w".into(),
        worktrees: vec!["/t/my task/a; $(x)".into(), "/t/my task/a; $(x)".into()],
    };
    assert_eq!(
        build_argv(&h[5], None, None, &reach),
        ["other", "--dir", "/t/my task/a; $(x)"]
    );
    assert_eq!(
        serde_json::to_value(&h[5]).unwrap()["addDirArgs"],
        json!(["--dir", "{dir}"])
    );
}

fn resolved(v: Value) -> (Vec<Harness>, Vec<String>) {
    let mut w = Vec::new();
    let h = resolve(&v, &mut w);
    (h, w)
}

#[test]
fn defaults_are_claude_copilot_opencode_codex_and_gemini() {
    let d = default_harnesses();
    assert_eq!(d[0].id, "claude");
    assert_eq!(d[0].command, ["claude"]);
    assert_eq!(d[0].model_args, ["--model", "{model}"]);
    assert_eq!(d[0].prompt_args, ["{prompt}"]);
    assert_eq!(d[0].models, ["opus", "sonnet", "haiku"]);
    assert_eq!(d[1].id, "copilot");
    assert_eq!(d[1].prompt_args, ["-i", "{prompt}"]);
    assert_eq!(d.len(), 5);
    assert_eq!(d[2].id, "opencode");
    assert_eq!(d[2].command, ["opencode"]);
    assert_eq!(d[2].model_args, ["--model", "{model}"]);
    assert_eq!(d[2].prompt_args, ["--prompt", "{prompt}"]);
    assert!(d[2].models.is_empty());
    assert_eq!(d[3].id, "codex");
    assert_eq!(d[4].id, "gemini");
    assert_eq!(d[4].command, ["gemini"]);
    assert_eq!(d[4].prompt_args, ["--prompt-interactive", "{prompt}"]);
    assert!(d[4].resume_args.is_empty());
    assert!(d[4].add_dir_args.is_empty());
}

#[test]
fn opencode_builds_its_argv() {
    let h = &default_harnesses()[2];
    assert_eq!(plain_argv(h, None, None), ["opencode"]);
    assert_eq!(
        plain_argv(h, Some("anthropic/opus"), Some("a b; $(x)")),
        [
            "opencode",
            "--model",
            "anthropic/opus",
            "--prompt",
            "a b; $(x)"
        ]
    );
    assert_eq!(
        plain_resume(h, "ses_1").unwrap(),
        ["opencode", "--session", "ses_1"]
    );
}

#[test]
fn defaults_end_and_resume_a_session() {
    for h in default_harnesses().into_iter().take(2) {
        assert_eq!(h.exit_input.as_deref(), Some("/exit"), "{}", h.id);
        assert_eq!(h.resume_args, ["--resume", "{session}"], "{}", h.id);
    }
}

#[test]
fn a_config_entry_sets_or_drops_the_print_arguments() {
    let (h, w) = resolved(json!({
        "claude": {"command": ["claude"]},
        "other": {"command": ["other"], "printArgs": ["--print", "{prompt}"]},
        "bad": {"command": ["bad"], "printArgs": "x"}
    }));
    assert_eq!(w.len(), 1);
    assert!(h[0].print_args.is_empty());
    assert_eq!(h[5].print_args, ["--print", "{prompt}"]);
    assert_eq!(
        serde_json::to_value(&h[5]).unwrap()["printArgs"][0],
        "--print"
    );
}

#[test]
fn defaults_take_slash_skills_and_a_config_entry_sets_it() {
    for h in default_harnesses() {
        assert_eq!(
            h.slash_skills,
            h.id == "claude" || h.id == "copilot",
            "{}",
            h.id
        );
    }
    let (h, w) = resolved(json!({
        "claude": {"command": ["claude"]},
        "other": {"command": ["other"], "slashSkills": true},
        "plain": {"command": ["plain"]},
        "bad": {"command": ["bad"], "slashSkills": "yes"}
    }));
    assert_eq!(w.len(), 1);
    assert!(!h[0].slash_skills, "an entry replaces the default");
    let by_id = |id: &str| h.iter().find(|x| x.id == id).unwrap();
    assert!(by_id("other").slash_skills);
    assert!(!by_id("plain").slash_skills);
    assert_eq!(
        serde_json::to_value(by_id("other")).unwrap()["slashSkills"],
        true
    );
}

#[test]
fn defaults_name_the_skill_directory_of_each_agent() {
    let home = std::path::Path::new("/home/u");
    let dirs: Vec<_> = default_harnesses()
        .iter()
        .filter_map(|h| skills_dir_path(h, home))
        .collect();
    assert_eq!(
        dirs,
        [
            home.join(".claude/skills"),
            home.join(".copilot/skills"),
            home.join(".config/opencode/skills"),
        ]
    );
    assert_eq!(
        serde_json::to_value(&default_harnesses()[0]).unwrap()["skillsDir"],
        "~/.claude/skills"
    );
}

#[test]
fn a_config_entry_sets_or_drops_the_skill_directory() {
    let (h, w) = resolved(json!({
        "claude": {"command": ["claude"]},
        "other": {"command": ["other"], "skillsDir": "/opt/skills"},
        "tilde": {"command": ["t"], "skillsDir": "~"},
        "bad": {"command": ["bad"], "skillsDir": ""}
    }));
    assert_eq!(w.len(), 1);
    let home = std::path::Path::new("/home/u");
    let by_id = |id: &str| h.iter().find(|x| x.id == id).unwrap();
    assert_eq!(skills_dir_path(by_id("claude"), home), None);
    assert_eq!(
        skills_dir_path(by_id("other"), home),
        Some("/opt/skills".into())
    );
    assert_eq!(skills_dir_path(by_id("tilde"), home), Some(home.into()));
}

#[test]
fn claude_takes_an_account_through_its_config_dir_and_the_argv_stays() {
    let d = default_harnesses();
    let dir = std::path::Path::new("/home/u/.claude work");
    let env = crate::accounts::env_of(&d[0], dir).unwrap();
    assert_eq!(env.len(), 1);
    assert_eq!(env["CLAUDE_CONFIG_DIR"], "/home/u/.claude work");
    // The account is only the environment: the argv of a start and a resume is the same.
    assert_eq!(plain_argv(&d[0], None, Some("go")), ["claude", "go"]);
    assert_eq!(
        plain_resume(&d[0], "s1").unwrap(),
        ["claude", "--resume", "s1"]
    );
    assert_eq!(crate::accounts::env_of(&d[1], dir), None);
    assert_eq!(crate::accounts::env_of(&d[2], dir), None);
    assert_eq!(
        serde_json::to_value(&d[0]).unwrap()["accountEnv"],
        "CLAUDE_CONFIG_DIR"
    );
}

#[test]
fn a_config_entry_sets_or_refuses_an_account_env() {
    let (h, w) = resolved(json!({
        "claude": {"command": ["claude"]},
        "other": {"command": ["other"], "accountEnv": "CODEX_HOME"},
        "bad": {"command": ["bad"], "accountEnv": "X=1; rm"}
    }));
    assert_eq!(w.len(), 1);
    let by_id = |id: &str| h.iter().find(|x| x.id == id).unwrap();
    assert_eq!(
        by_id("claude").account_env,
        None,
        "an entry replaces the default"
    );
    assert_eq!(by_id("other").account_env.as_deref(), Some("CODEX_HOME"));
    assert!(is_env_name("_A1") && !is_env_name("1A") && !is_env_name(""));
}

#[test]
fn every_built_in_reads_the_prompt_from_stdin_and_keeps_it_out_of_the_argv() {
    let prompt = "Rules.\r\n\nDiff:\n+secret line";
    let argvs: Vec<_> = default_harnesses()
        .iter()
        .map(|h| {
            let call = build_print_call(h, prompt).unwrap();
            assert_eq!(call.input.as_deref(), Some(prompt), "{}", h.id);
            assert_eq!(call.id, h.id);
            for a in &call.argv {
                assert!(!a.contains(['\r', '\n']) && !a.contains("secret"), "{a:?}");
            }
            call.argv
        })
        .collect();
    let expected: [&[&str]; 5] = [
        &["claude", "-p"],
        &["copilot", "-s"],
        &["opencode", "run"],
        &["codex", "exec", "-"],
        &["gemini"],
    ];
    assert_eq!(argvs, expected);
}

#[test]
fn a_harness_without_print_stdin_takes_the_prompt_as_one_argument() {
    let (h, w) = resolved(json!({
        "claude": {"command": ["claude"], "printArgs": ["-p", "{prompt}"]},
        "none": {"command": ["none"]},
        "flagless": {"command": ["f"], "printArgs": ["-p"]}
    }));
    assert!(w.is_empty());
    let by_id = |id: &str| h.iter().find(|x| x.id == id).unwrap();
    let call = build_print_call(by_id("claude"), "a b; $(x)\nc").unwrap();
    assert_eq!(call.argv, ["claude", "-p", "a b; $(x)\nc"]);
    assert_eq!(call.input, None);
    assert_eq!(build_print_call(by_id("none"), "x"), None);
    assert_eq!(build_print_call(by_id("flagless"), "x"), None);
}

#[test]
fn a_config_entry_sets_print_stdin_and_refuses_a_prompt_in_its_arguments() {
    let (h, w) = resolved(json!({
        "other": {"command": ["other"], "printStdin": true},
        "both": {"command": ["b"], "printStdin": true, "printArgs": ["{prompt}"]},
        "text": {"command": ["t"], "printStdin": "yes"}
    }));
    assert_eq!(w.len(), 2, "{w:?}");
    let other = h.iter().find(|x| x.id == "other").unwrap();
    assert!(!h.iter().any(|x| x.id == "both" || x.id == "text"));
    assert_eq!(build_print_call(other, "p").unwrap().argv, ["other"]);
    assert_eq!(serde_json::to_value(other).unwrap()["printStdin"], true);
}

#[test]
fn codex_resumes_a_session_with_its_subcommand() {
    let d = default_harnesses();
    assert_eq!(d[3].resume_args, ["resume", "{session}"]);
    assert_eq!(
        plain_resume(&d[3], "s1").unwrap(),
        ["codex", "resume", "s1"]
    );
}

#[test]
fn only_codex_reports_with_its_first_turn() {
    for h in default_harnesses() {
        assert_eq!(reports_with_first_turn(&h.id), h.id == "codex", "{}", h.id);
    }
    assert!(!reports_with_first_turn("other"));
}

#[test]
fn parses_exit_input_and_resume_args() {
    let (h, w) = resolved(json!({
        "claude": {"command": ["claude"], "exitInput": "/quit", "resumeArgs": ["-r", "{session}"]},
        "other": {"command": ["other"]}
    }));
    assert!(w.is_empty());
    assert_eq!(h[0].exit_input.as_deref(), Some("/quit"));
    assert_eq!(h[0].resume_args, ["-r", "{session}"]);
    assert_eq!(h[5].exit_input, None);
    assert!(h[5].resume_args.is_empty());
    let wire = serde_json::to_value(&h[0]).unwrap();
    assert_eq!(wire["exitInput"], "/quit");
    assert_eq!(wire["resumeArgs"], json!(["-r", "{session}"]));
}

#[test]
fn invalid_exit_input_and_resume_args_warn() {
    let (h, w) = resolved(json!({
        "a": {"command": ["a"], "exitInput": ""},
        "b": {"command": ["b"], "resumeArgs": "x"}
    }));
    assert_eq!(h.len(), 5);
    assert_eq!(w.len(), 2);
}

#[test]
fn parses_interrupt_input() {
    let (h, w) = resolved(json!({
        "claude": {"command": ["claude"]},
        "mine": {"command": ["mine"], "interruptInput": "\u{1b}\u{1b}"},
        "bad": {"command": ["bad"], "interruptInput": ""},
        "worse": {"command": ["worse"], "interruptInput": 27}
    }));
    assert_eq!(h[0].interrupt_input, None, "an own entry sets its own");
    assert_eq!(h[5].id, "mine");
    assert_eq!(h[5].interrupt_input.as_deref(), Some("\u{1b}\u{1b}"));
    assert_eq!(h.len(), 6);
    assert_eq!(
        w,
        [
            "harnesses.bad: interruptInput must be a non-empty string; ignored",
            "harnesses.worse: interruptInput must be a non-empty string; ignored"
        ]
    );
}

#[test]
fn only_the_harnesses_known_to_stop_at_one_esc_have_an_interrupt_input() {
    let with: Vec<_> = default_harnesses()
        .into_iter()
        .filter_map(|h| Some((h.id, h.interrupt_input?)))
        .collect();
    let esc = |id: &str| (id.to_owned(), "\u{1b}".to_owned());
    assert_eq!(with, [esc("claude"), esc("codex")]);
}

#[test]
fn resume_argv_expands_per_element() {
    let h = &default_harnesses()[0];
    assert_eq!(
        plain_resume(h, "abc-123").unwrap(),
        ["claude", "--resume", "abc-123"]
    );
    let spaced = "my session; $(id) \"q\"";
    assert_eq!(
        plain_resume(&default_harnesses()[1], spaced).unwrap(),
        ["copilot", "--resume", spaced]
    );
    let mut h = h.clone();
    h.resume_args = vec!["--resume={session}".into()];
    assert_eq!(plain_resume(&h, "a b").unwrap(), ["claude", "--resume=a b"]);
}

#[test]
fn a_harness_without_resume_args_has_no_resume_argv() {
    let (h, _) = resolved(json!({"other": {"command": ["other"]}}));
    assert_eq!(plain_resume(&h[5], "s"), None);
}

#[test]
fn parses_an_entry_and_overrides_a_default() {
    let (h, w) = resolved(json!({
        "claude": {"command": ["claude", "--x"], "modelArgs": ["-m", "{model}"],
                   "promptArgs": ["{prompt}"], "models": ["a"], "defaultModel": "a"},
        "other": {"command": ["other"]}
    }));
    assert!(w.is_empty());
    assert_eq!(h.len(), 6);
    assert_eq!(h[0].command, ["claude", "--x"]);
    assert_eq!(h[0].default_model.as_deref(), Some("a"));
    assert_eq!(h[5].id, "other");
    assert!(h[5].models.is_empty());
}

#[test]
fn invalid_entries_warn_and_keep_defaults() {
    let (h, w) = resolved(json!({
        "claude": {"command": "claude"},
        "a": {"command": []},
        "b": {"command": ["b"], "models": [1]},
        "c": {"command": ["c"], "defaultModel": ""},
        "d": 5
    }));
    assert_eq!(h, default_harnesses());
    assert_eq!(w.len(), 5);
    assert!(w.contains(
        &"harnesses.a: command must be a non-empty array of strings; ignored".to_owned()
    ));
    let (h, w) = resolved(json!([]));
    assert_eq!(h, default_harnesses());
    assert_eq!(w, ["harnesses must be an object"]);
}

#[test]
fn no_model_means_no_model_args() {
    let h = &default_harnesses()[0];
    assert_eq!(plain_argv(h, None, None), ["claude"]);
    assert_eq!(plain_argv(h, Some(" "), Some("go")), ["claude", "go"]);
    assert_eq!(
        plain_argv(h, Some("opus"), Some("go")),
        ["claude", "--model", "opus", "go"]
    );
}

#[test]
fn default_model_applies_when_none_is_chosen() {
    let mut h = default_harnesses()[0].clone();
    h.default_model = Some("sonnet".into());
    assert_eq!(plain_argv(&h, None, None), ["claude", "--model", "sonnet"]);
    assert_eq!(
        plain_argv(&h, Some("haiku"), None),
        ["claude", "--model", "haiku"]
    );
}

#[test]
fn a_hostile_prompt_stays_one_argv_element() {
    let h = &default_harnesses()[1];
    let prompt = "fix it; rm -rf / \"$(whoami)\" `id`\nline two 'q'";
    let argv = plain_argv(h, Some("auto"), Some(prompt));
    assert_eq!(argv, ["copilot", "--model", "auto", "-i", prompt]);
}

#[test]
fn placeholders_expand_inside_an_element() {
    let mut h = default_harnesses()[0].clone();
    h.model_args = vec!["--model={model}".into()];
    assert_eq!(
        plain_argv(&h, Some("opus"), None),
        ["claude", "--model=opus"]
    );
}

#[test]
fn a_windows_npm_shim_makes_a_harness_available() {
    let exists = |p: &std::path::Path| p == std::path::Path::new("/npm").join("copilot.cmd");
    let found = |p: &str, windows: bool| {
        gui_path::resolve_program_with(p, "/npm", windows, Some(".EXE;.CMD"), exists).is_some()
    };
    assert!(found("copilot", true));
    assert!(!found("copilot", false));
    assert!(!found("claude", true));
    assert!(!found("opencode", true));
    assert!(!found("gemini", true));
}

#[test]
fn availability_follows_the_lookup() {
    let info = info_with(default_harnesses(), |p| p == "opencode");
    assert!(!info[0].available);
    assert!(!info[1].available);
    assert!(info[2].available);
    assert!(!info[3].available);
    assert!(!info[4].available);
    let info = info_with(default_harnesses(), |p| p == "gemini");
    assert!(info[4].available);
    assert!(!info[0].available);
    let info = info_with(default_harnesses(), |p| p == "claude");
    assert!(info[0].available);
    assert!(!info[1].available);
    assert!(!info[2].available);
    let wire = serde_json::to_value(&info[0]).unwrap();
    assert_eq!(wire["id"], "claude");
    assert_eq!(wire["available"], true);
    assert_eq!(wire["modelArgs"], json!(["--model", "{model}"]));
}
