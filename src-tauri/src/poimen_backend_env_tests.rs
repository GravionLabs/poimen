//! `space.create` with a layout through the backend, and a task's `env` in it (#992).

use super::*;
use crate::backend::LayoutRequest;

#[test]
fn a_tasks_env_goes_into_space_create() {
    let (backend, log, _dir) = backend_for("space-env", vec![], false);
    let env = std::collections::BTreeMap::from([
        ("POIMEN_ISSUE".to_owned(), "12".to_owned()),
        ("POIMEN_BRANCH".to_owned(), "feat/12-x".to_owned()),
    ]);
    let request = LayoutRequest {
        env: Some(&env),
        ..layout_request("/work/api", None, None)
    };
    backend.create_space_with_layout(request).unwrap().unwrap();
    assert_eq!(
        params_of(&log, "space.create")["env"],
        json!({"POIMEN_ISSUE": "12", "POIMEN_BRANCH": "feat/12-x"})
    );
}

#[test]
fn a_start_lane_goes_into_space_create_and_none_sends_no_status() {
    let (backend, log, _dir) = backend_for("space-status", vec![], false);
    let request = LayoutRequest {
        status: Some("in-progress"),
        ..layout_request("/work/api", None, None)
    };
    backend.create_space_with_layout(request).unwrap().unwrap();
    assert_eq!(
        params_of(&log, "space.create")["status"],
        json!("in-progress")
    );
    let (backend, log, _dir) = backend_for("space-no-status", vec![], false);
    backend
        .create_space_with_layout(layout_request("/work/api", None, None))
        .unwrap()
        .unwrap();
    assert_eq!(params_of(&log, "space.create").get("status"), None);
}

#[test]
fn the_repositories_of_a_multi_repo_task_go_into_space_create_and_come_back_in_the_snapshot() {
    let (backend, log, _dir) = backend_for("space-repos", vec![], false);
    let wire = json!([
        {"owner": "acme", "repo": "api", "path": "/t/x/api", "branch": "feat/x", "base": "main"},
        {"owner": "acme", "repo": "web", "path": "/t/x/web", "branch": "feat/x"}
    ]);
    let repos: Vec<poimen_client::protocol::SpaceRepo> =
        serde_json::from_value(wire.clone()).unwrap();
    let request = LayoutRequest {
        repos: &repos,
        ..layout_request("/t/x", None, None)
    };
    backend.create_space_with_layout(request).unwrap().unwrap();
    assert_eq!(params_of(&log, "space.create")["repos"], wire);

    let layout: SpaceList = serde_json::from_value(json!({"spaces": [
        {"id": "s1", "name": "x", "cwd": "/t/x", "repos": wire},
        {"id": "s2", "name": "plain", "cwd": "/work/plain"}
    ], "tabs": []}))
    .unwrap();
    let snapshot = serde_json::to_value(map_snapshot(&layout, &[])).unwrap();
    assert_eq!(snapshot["spaces"][0]["repos"], wire);
    assert_eq!(snapshot["spaces"][1].get("repos"), None);
}

pub(super) fn layout_request<'a>(
    cwd: &'a str,
    decision: Option<&'a trust::Decision>,
    command: Option<&'a str>,
) -> LayoutRequest<'a> {
    LayoutRequest {
        issue: None,
        cwd,
        label: "api",
        decision,
        command,
        env: None,
        status: None,
        repos: &[],
    }
}

#[test]
fn a_new_space_with_layout_is_built_by_the_server() {
    let (backend, log, _dir) = backend_for("space-layout", vec![], false);
    let request = layout_request("/work/api", None, Some("claude 'x'"));
    let outcome = backend.create_space_with_layout(request).unwrap().unwrap();
    assert_eq!(
        outcome,
        LaidOut::Created {
            space_id: "s9".into(),
            warnings: vec!["template app: harness codex is not installed".into()],
            setup_started: true,
        }
    );
    assert_eq!(
        params_of(&log, "space.create"),
        json!({"name": "api", "cwd": "/work/api", "layout": true, "command": "claude 'x'"})
    );
    // The server built the space: no terminal, split or input from the app.
    assert_eq!(lock(&log).len(), 1);
}
