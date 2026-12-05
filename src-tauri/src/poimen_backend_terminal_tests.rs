//! Terminal and space status requests through the backend: input, renames, `space.set_status` (#1603).

use super::*;

#[test]
fn sent_text_ends_with_enter_and_a_blank_label_falls_back_to_the_directory() {
    let (backend, log, _dir) = backend_for("input", vec![], false);
    backend.send_input("t1", "claude").unwrap();
    assert_eq!(params_of(&log, "terminal.input")["data"], "claude\r");
    backend.rename_terminal("t1", Some("  ")).unwrap();
    assert_eq!(params_of(&log, "terminal.rename")["name"], "api");
}

#[test]
fn a_server_without_space_set_status_is_told_apart_by_its_error_text() {
    // The test server answers `unknown_method` to a request it has no arm for.
    let (backend, log, _dir) = backend_for("set-status-old", vec![], false);
    let err = backend
        .set_space_status("s1", "in-review", Some("s2"))
        .unwrap_err();
    assert_eq!(err, "unknown_method");
    let params = params_of(&log, "space.set_status");
    assert_eq!(params["status"], "in-review");
    assert_eq!(params["before"], "s2");
}

#[test]
fn renaming_the_only_terminal_of_a_tab_renames_the_tab_too() {
    let (backend, log, _dir) = backend_for("rename-alone", vec![], false);
    backend.rename_terminal("t1", Some(" build ")).unwrap();
    assert_eq!(
        params_of(&log, "tab.rename"),
        json!({"tab_id": "tab1", "name": "build"})
    );
}
