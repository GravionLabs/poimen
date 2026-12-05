//! Tests of the space commands and of `space_create` through a fake backend (moved from `lib.rs`).

use super::*;
use crate::backend_fake::FakeBackend;
use crate::poimen_backend;
use crate::space_create::qualify_like;
use crate::space_create::{create_space_with, remote_create_space};
use crate::spaces::is_agent_command;
use backend::Snapshot;
use serde_json::{Value, json};

/// A snapshot from its neutral wire shape (missing fields take their defaults).
fn snapshot_of(wire: Value) -> Snapshot {
    serde_json::from_value(wire).unwrap()
}

// The command layer through a fake backend.

fn tmp_dir() -> String {
    std::env::temp_dir()
        .to_string_lossy()
        .trim_end_matches('/')
        .to_owned()
}

#[test]
fn create_space_focuses_an_existing_space_for_the_directory() {
    let fake = FakeBackend::default();
    let dir = tmp_dir();
    *fake.snapshot.lock().unwrap() = snapshot_of(json!({
        "spaces": [{ "space_id": "w2", "label": "demo", "number": 1 }],
        "terminals": [{ "terminal_id": "w2:p1", "space_id": "w2", "cwd": dir }],
    }));
    let outcome = create_space_with(
        &fake,
        None,
        &dir,
        None,
        None,
        Some("claude 'x'"),
        Default::default(),
    )
    .unwrap();
    assert!(!outcome.created);
    assert_eq!(outcome.space_id, "w2");
    // Focused only: no layout, no command.
    assert_eq!(fake.calls(), ["snapshot", "focus w2"]);
}

#[test]
fn create_space_focuses_a_task_space_without_terminals_on_the_poimen_backend() {
    let fake = FakeBackend::default();
    let dir = tmp_dir();
    let space = poimen_client::protocol::Space {
        id: "s3".into(),
        name: "#12 Add picker".into(),
        cwd: dir.clone(),
        ..Default::default()
    };
    *fake.snapshot.lock().unwrap() = poimen_backend::map_snapshot(
        &poimen_client::protocol::SpaceList {
            spaces: vec![space],
            tabs: Vec::new(),
        },
        &[],
    );
    let outcome = create_space_with(
        &fake,
        None,
        &dir,
        Some("#12 Add picker"),
        None,
        Some("c"),
        Default::default(),
    )
    .unwrap();
    assert!(!outcome.created);
    assert_eq!(outcome.space_id, "s3");
    assert_eq!(fake.calls(), ["snapshot", "focus s3"]);
}

fn home_with_templates(config: &str) -> (crate::test_dir::TestDir, String) {
    let home = crate::test_dir::TestDir::new("poimen-tpl-");
    std::fs::create_dir_all(home.join(".config/poimen")).unwrap();
    std::fs::write(home.join(".config/poimen/config.json"), config).unwrap();
    let dir = home.join("src/app");
    std::fs::create_dir_all(&dir).unwrap();
    let dir = dir.to_string_lossy().into_owned();
    (home, dir)
}

#[test]
fn resolve_space_template_names_the_template_or_nothing() {
    let (home, dir) = home_with_templates(
        r#"{"spaceTemplates":[{"name":"app","match":{"dir":"~/src"},"agent":"claude"}]}"#,
    );
    assert_eq!(
        resolve_space_template_with(Some(&home), &dir),
        Some(TemplateHint {
            name: "app".into(),
            agent: "claude".into(),
            default: false,
        })
    );
    let outside = home.to_string_lossy().into_owned();
    assert_eq!(resolve_space_template_with(Some(&home), &outside), None);
    assert_eq!(
        resolve_space_template_with(Some(&home), "/no/such/dir"),
        None
    );
    assert_eq!(resolve_space_template_with(None, &dir), None);
}

#[test]
fn the_default_template_is_marked_as_the_default_in_the_hint() {
    let (home, dir) =
        home_with_templates(r#"{"spaceTemplates":[{"name":"default","agent":"copilot"}]}"#);
    assert_eq!(
        resolve_space_template_with(Some(&home), &dir),
        Some(TemplateHint {
            name: "default".into(),
            agent: "copilot".into(),
            default: true,
        })
    );
}

#[test]
fn a_backend_that_cannot_build_layouts_is_refused_and_creates_nothing() {
    let fake = FakeBackend::default();
    let err = create_space_with(
        &fake,
        None,
        &tmp_dir(),
        None,
        None,
        None,
        Default::default(),
    )
    .unwrap_err();
    assert_eq!(err, "this backend cannot build a layout");
    assert_eq!(fake.calls(), ["snapshot"]);
}

#[test]
fn create_space_rejects_a_missing_directory_before_calling_the_backend() {
    let fake = FakeBackend::default();
    assert!(
        create_space_with(
            &fake,
            None,
            "/no/such/dir/at/all",
            None,
            None,
            None,
            Default::default()
        )
        .is_err()
    );
    assert!(fake.calls().is_empty());
}

// Spaces on a machine (#283).

#[test]
fn remote_create_space_builds_the_layout_without_checking_the_local_disk() {
    let fake = layout_backend(built("s1"));
    let out = remote_create_space(
        &fake,
        "/srv/wt/app-12",
        "#12 x",
        Some("claude"),
        Default::default(),
    )
    .unwrap();
    assert!(out.created);
    assert_eq!(out.space_id, "s1");
    let calls = fake.calls();
    assert!(
        calls.contains(&"create_space_with_layout /srv/wt/app-12 #12 x - claude".to_string()),
        "{calls:?}"
    );
}

#[test]
fn remote_create_space_focuses_an_existing_space_and_creates_nothing() {
    let fake = layout_backend(built("s1"));
    *fake.snapshot.lock().unwrap() = snapshot_of(json!({
        "spaces": [{"space_id": "s7", "label": "x", "cwd": "/srv/wt/app-12"}],
        "terminals": [],
    }));
    let out = remote_create_space(&fake, "/srv/wt/app-12", "x", None, Default::default()).unwrap();
    assert!(!out.created);
    assert_eq!(out.space_id, "s7");
    assert!(!fake.calls().iter().any(|c| c.starts_with("create_space")));
}

#[test]
fn remote_create_space_refuses_an_untrusted_project_and_a_failing_server() {
    let ask = backend::LaidOut::Trust(trust::TrustRequest {
        root: "/r".into(),
        files: Vec::new(),
        hash: "h".into(),
        commands: Vec::new(),
    });
    let err =
        remote_create_space(&layout_backend(ask), "/r", "l", None, Default::default()).unwrap_err();
    assert!(err.contains("not trusted"), "{err}");
    let fake = layout_backend(built("s1"));
    fake.fail_on("create_space_with_layout");
    assert_eq!(
        remote_create_space(&fake, "/r", "l", None, Default::default()),
        Err("boom".into())
    );
}

// A backend that builds the layout itself (poimen-server's `space.create`).

fn layout_backend(answer: backend::LaidOut) -> FakeBackend {
    let fake = FakeBackend::default();
    *fake.laid_out.lock().unwrap() = Some(answer);
    fake
}

fn built(space_id: &str) -> backend::LaidOut {
    backend::LaidOut::Created {
        space_id: space_id.into(),
        warnings: vec!["layout: pane x could not be split".into()],
        setup_started: true,
    }
}

/// A directory with a project file whose `setup` is not trusted by anyone.
fn untrusted_project() -> (crate::test_dir::TestDir, String) {
    let dir = crate::test_dir::TestDir::new("poimen-513-");
    std::fs::create_dir_all(dir.join(".poimen")).unwrap();
    std::fs::write(dir.join(".poimen/config.json"), r#"{"setup": "make"}"#).unwrap();
    let path = dir.to_string_lossy().into_owned();
    (dir, path)
}

#[test]
fn a_layout_backend_builds_the_new_space_and_the_app_only_focuses_it() {
    let fake = layout_backend(built("s9"));
    let dir = tmp_dir();
    let outcome = create_space_with(
        &fake,
        None,
        &dir,
        Some("demo"),
        None,
        None,
        Default::default(),
    )
    .unwrap();
    assert_eq!(
        outcome,
        spaces::SpaceOutcome {
            space_id: "s9".into(),
            created: true,
            warnings: vec!["layout: pane x could not be split".into()],
            setup_started: true,
            trust: None,
        }
    );
    // No terminal, split, rename or input from the app: the server builds the layout.
    assert_eq!(
        fake.calls(),
        [
            "snapshot".to_owned(),
            format!("create_space_with_layout {dir} demo - -"),
            "focus s9".to_owned(),
        ]
    );
}

#[test]
fn a_layout_backend_gets_the_task_command_and_the_trust_answer() {
    let fake = layout_backend(built("s9"));
    let (_guard, dir) = untrusted_project();
    let decision = trust::Decision::Trust { hash: "abc".into() };
    create_space_with(
        &fake,
        None,
        &dir,
        Some("#12 x"),
        Some(decision),
        Some("claude 'x'"),
        Default::default(),
    )
    .unwrap();
    assert_eq!(
        fake.calls()[1],
        format!("create_space_with_layout {dir} #12 x trust:abc claude 'x'")
    );
    let fake = layout_backend(built("s9"));
    create_space_with(
        &fake,
        None,
        &dir,
        None,
        Some(trust::Decision::Without),
        None,
        Default::default(),
    )
    .unwrap();
    assert!(
        fake.calls()[1].ends_with(" without -"),
        "{:?}",
        fake.calls()
    );
}

#[test]
fn the_trust_question_of_a_layout_backend_reaches_the_dialog_and_nothing_is_focused() {
    let request = trust::TrustRequest {
        root: "/work/app".into(),
        files: vec!["/work/app/.poimen/config.json".into()],
        hash: "abc".into(),
        commands: vec![trust::ListedCommand {
            what: "setup".into(),
            command: "make".into(),
        }],
    };
    let fake = layout_backend(backend::LaidOut::Trust(request.clone()));
    let dir = tmp_dir();
    let outcome =
        create_space_with(&fake, None, &dir, None, None, None, Default::default()).unwrap();
    assert!(!outcome.created);
    assert_eq!(outcome.space_id, "");
    assert_eq!(outcome.trust, Some(request));
    assert_eq!(fake.calls().len(), 2, "no focus: {:?}", fake.calls());
}

#[test]
fn the_app_does_not_gate_the_project_file_of_a_layout_backend() {
    // The server asks for trust; the app creates the space as it is.
    let (_guard, dir) = untrusted_project();
    let fake = layout_backend(built("s9"));
    let outcome =
        create_space_with(&fake, None, &dir, None, None, None, Default::default()).unwrap();
    assert!(outcome.created && outcome.trust.is_none());
}

#[test]
fn an_existing_space_is_focused_without_asking_a_layout_backend() {
    let fake = layout_backend(built("s9"));
    let dir = tmp_dir();
    *fake.snapshot.lock().unwrap() = snapshot_of(json!({
        "spaces": [{ "space_id": "s2", "label": "demo", "number": 1 }],
        "terminals": [{ "terminal_id": "t1", "space_id": "s2", "cwd": dir }],
    }));
    let outcome =
        create_space_with(&fake, None, &dir, None, None, Some("c"), Default::default()).unwrap();
    assert!(!outcome.created);
    assert_eq!(fake.calls(), ["snapshot", "focus s2"]);
}

#[test]
fn a_failing_layout_create_is_an_error_and_focuses_nothing() {
    let fake = layout_backend(built("s9"));
    fake.fail_on("create_space_with_layout");
    let err = create_space_with(
        &fake,
        None,
        &tmp_dir(),
        None,
        None,
        None,
        Default::default(),
    )
    .unwrap_err();
    assert_eq!(err, "boom");
    assert_eq!(fake.calls(), ["snapshot"]);
}

// Rebuilding a space that came back without terminals after a server restart (#579).

/// A fake whose snapshot has the persisted space `s1` in `cwd` and no terminals, as the
/// poimen backend reports it right after a restart.
fn restarted(cwd: &str) -> FakeBackend {
    let fake = FakeBackend::default();
    let space = poimen_client::protocol::Space {
        id: "s1".into(),
        name: "app".into(),
        cwd: cwd.into(),
        ..Default::default()
    };
    *fake.snapshot.lock().unwrap() = poimen_backend::map_snapshot(
        &poimen_client::protocol::SpaceList {
            spaces: vec![space],
            tabs: Vec::new(),
        },
        &[],
    );
    fake
}

const SHELLS: &str = r#"{"spaces":{"layout":{"panes":[{"name":"main"},
    {"name":"logs","split":{"from":"main","direction":"down","ratio":0.5}}]}}}"#;

#[test]
fn an_agent_pane_needs_consent_and_nothing_is_created() {
    // No user config: the built-in default with `claude` in the root pane.
    let fake = restarted(&tmp_dir());
    let out = rebuild_space_with(&fake, None, "s1", None, false).unwrap();
    let RebuildOutcome::Consent { reasons } = out else {
        panic!("expected consent, got {out:?}");
    };
    assert_eq!(reasons, ["pane \"agent\" starts an agent: claude"]);
    assert_eq!(fake.calls(), ["snapshot"]);
}

#[test]
fn a_template_agent_needs_consent() {
    let (home, dir) = home_with_templates(
        r#"{"harnesses":{"sh1":{"command":["sh"]}},
        "spaceTemplates":[{"name":"app","match":{"dir":"~/src"},"agent":"sh1",
          "layout":{"panes":[{"name":"main"}]}}]}"#,
    );
    let fake = restarted(&dir);
    let out = rebuild_space_with(&fake, Some(&home), "s1", None, false).unwrap();
    assert!(matches!(out, RebuildOutcome::Consent { .. }), "{out:?}");
    assert_eq!(fake.calls(), ["snapshot"]);
}

#[test]
fn a_space_with_terminals_is_left_alone() {
    let dir = tmp_dir();
    let fake = FakeBackend::default();
    *fake.snapshot.lock().unwrap() = snapshot_of(json!({
        "spaces": [{ "space_id": "s1", "label": "app", "number": 1, "cwd": dir }],
        "terminals": [{ "terminal_id": "t1", "space_id": "s1", "cwd": dir }],
    }));
    let out = rebuild_space_with(&fake, None, "s1", None, true).unwrap();
    assert_eq!(out, RebuildOutcome::NotEmpty);
    assert_eq!(fake.calls(), ["snapshot"]);
    // A space that is gone is nothing to do either.
    let out = rebuild_space_with(&fake, None, "s9", None, true).unwrap();
    assert_eq!(out, RebuildOutcome::NotEmpty);
}

#[test]
fn a_space_whose_directory_is_gone_stays_empty_with_a_hint() {
    let fake = restarted("/no/such/dir/at/all");
    let out = rebuild_space_with(&fake, None, "s1", None, true).unwrap();
    assert_eq!(
        out,
        RebuildOutcome::Missing {
            reason: "the directory /no/such/dir/at/all no longer exists".into()
        }
    );
    let fake = restarted("");
    let out = rebuild_space_with(&fake, None, "s1", None, true).unwrap();
    assert!(matches!(out, RebuildOutcome::Missing { .. }));
    assert_eq!(fake.calls(), ["snapshot"]);
}

#[test]
fn an_untrusted_project_file_needs_consent_until_it_is_trusted() {
    let (home, dir) = home_with_templates(SHELLS);
    let poimen_dir = std::path::Path::new(&dir).join(".poimen");
    std::fs::create_dir_all(&poimen_dir).unwrap();
    std::fs::write(
        poimen_dir.join("config.json"),
        r#"{"layout":{"panes":[{"name":"dev","command":"pnpm dev"}]},"setup":"pnpm i"}"#,
    )
    .unwrap();
    let fake = restarted(&dir);
    // Automatic: consent needed, nothing created.
    let out = rebuild_space_with(&fake, Some(&home), "s1", None, false).unwrap();
    assert_eq!(
        out,
        RebuildOutcome::Consent {
            reasons: vec!["the project file is not trusted yet".into()]
        }
    );
    assert_eq!(fake.calls(), ["snapshot"]);
    // Trusted: the setup needs consent, unconfirmed nothing is created.
    let sources = trust::Sources::read(&dir);
    settings::trust_project(&home, &sources.root, &sources.hash().unwrap()).unwrap();
    let out = rebuild_space_with(&fake, Some(&home), "s1", None, false).unwrap();
    assert_eq!(
        out,
        RebuildOutcome::Consent {
            reasons: vec!["setup runs: pnpm i".into()]
        }
    );
    assert_eq!(fake.calls(), ["snapshot", "snapshot"]);
}

#[test]
fn a_confirmed_rebuild_on_a_backend_that_cannot_build_layouts_is_refused() {
    let fake = restarted(&tmp_dir());
    let err = rebuild_space_with(&fake, None, "s1", None, true).unwrap_err();
    assert_eq!(err, "this backend cannot build a layout");
}

// The same rebuilds on a backend that builds layouts itself (poimen-server, #645).

/// [`restarted`] on a fake that answers `apply_layout` with `answer`.
fn restarted_layout(cwd: &str, answer: backend::LaidOut) -> FakeBackend {
    let fake = restarted(cwd);
    *fake.laid_out.lock().unwrap() = Some(answer);
    fake
}

fn trust_question(dir: &str) -> trust::TrustRequest {
    trust::TrustRequest {
        root: dir.into(),
        files: vec![format!("{dir}/.poimen/config.json")],
        hash: "abc".into(),
        commands: vec![],
    }
}

#[test]
fn a_layout_backend_rebuilds_the_space_itself_and_the_app_creates_nothing() {
    let (home, dir) = home_with_templates(SHELLS);
    let fake = restarted_layout(&dir, built("s1"));
    let out = rebuild_space_with(&fake, Some(&home), "s1", None, false).unwrap();
    assert_eq!(
        out,
        RebuildOutcome::Rebuilt {
            warnings: vec!["layout: pane x could not be split".into()],
            setup_started: true
        }
    );
    // No terminal, split, rename or input from the app: the server builds the layout.
    assert_eq!(
        fake.calls(),
        ["snapshot".to_owned(), format!("apply_layout s1 {dir} - -")]
    );
}

#[test]
fn a_layout_backend_still_needs_consent_for_an_agent_pane_before_anything_is_sent() {
    let fake = restarted_layout(&tmp_dir(), built("s1"));
    let out = rebuild_space_with(&fake, None, "s1", None, false).unwrap();
    assert!(matches!(out, RebuildOutcome::Consent { .. }), "{out:?}");
    assert_eq!(fake.calls(), ["snapshot"]);
    // Confirmed, the server builds it.
    let out = rebuild_space_with(&fake, None, "s1", None, true).unwrap();
    assert!(matches!(out, RebuildOutcome::Rebuilt { .. }), "{out:?}");
    assert_eq!(
        fake.calls().last().unwrap(),
        &format!("apply_layout s1 {} - -", tmp_dir())
    );
}

#[test]
fn a_layout_backend_answers_the_trust_question_and_stores_the_trust_itself() {
    let (home, dir) = home_with_templates(SHELLS);
    let poimen_dir = std::path::Path::new(&dir).join(".poimen");
    std::fs::create_dir_all(&poimen_dir).unwrap();
    let file = r#"{"layout":{"panes":[{"name":"dev","command":"pnpm dev"}]}}"#;
    std::fs::write(poimen_dir.join("config.json"), file).unwrap();
    let config = home.join(".config/poimen/config.json");

    // Unconfirmed: consent, nothing sent.
    let fake = restarted_layout(&dir, backend::LaidOut::Trust(trust_question(&dir)));
    let out = rebuild_space_with(&fake, Some(&home), "s1", None, false).unwrap();
    assert!(matches!(out, RebuildOutcome::Consent { .. }), "{out:?}");
    assert_eq!(fake.calls(), ["snapshot"]);
    // Confirmed: the server's question goes to the trust dialog.
    let out = rebuild_space_with(&fake, Some(&home), "s1", None, true).unwrap();
    assert_eq!(
        out,
        RebuildOutcome::Trust {
            request: trust_question(&dir)
        }
    );
    assert_eq!(
        fake.calls().last().unwrap(),
        &format!("apply_layout s1 {dir} - -")
    );

    // The answer goes to the server; the app writes nothing to the user config.
    let fake = restarted_layout(&dir, built("s1"));
    let hash = trust::sha256_hex(file);
    let decision = Some(trust::Decision::Trust { hash: hash.clone() });
    let out = rebuild_space_with(&fake, Some(&home), "s1", decision, true).unwrap();
    assert!(matches!(out, RebuildOutcome::Rebuilt { .. }), "{out:?}");
    assert_eq!(
        fake.calls().last().unwrap(),
        &format!("apply_layout s1 {dir} - trust:{hash}")
    );
    assert_eq!(std::fs::read_to_string(&config).unwrap(), SHELLS);
    let decision = Some(trust::Decision::Without);
    rebuild_space_with(&fake, Some(&home), "s1", decision, true).unwrap();
    assert_eq!(
        fake.calls().last().unwrap(),
        &format!("apply_layout s1 {dir} - without")
    );
}

#[test]
fn a_failing_apply_layout_is_an_error() {
    let (home, dir) = home_with_templates(SHELLS);
    let fake = restarted_layout(&dir, built("s1"));
    fake.fail_on("apply_layout");
    let err = rebuild_space_with(&fake, Some(&home), "s1", None, true).unwrap_err();
    assert_eq!(err, "boom");
    assert_eq!(fake.calls(), ["snapshot"]);
}

#[test]
fn a_returned_id_is_qualified_like_the_id_the_request_addressed() {
    assert_eq!(qualify_like("box::3", "9".into()), "box::9");
    assert_eq!(qualify_like("3", "9".into()), "9");
}

#[test]
fn agent_commands_are_recognized_by_their_program() {
    let harnesses = harness::default_harnesses();
    for command in [
        "claude",
        "claude --resume x",
        "/usr/bin/claude",
        "'copilot'",
    ] {
        assert!(is_agent_command(command, &harnesses), "{command}");
    }
    assert!(is_agent_command(r"C:\bin\Copilot.EXE -p x", &harnesses));
    for command in ["", "  ", "vim", "pnpm dev", "claudette"] {
        assert!(!is_agent_command(command, &harnesses), "{command}");
    }
}
