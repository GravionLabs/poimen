//! Wire shapes of events and fields, parsed and written back.

use poimen_protocol::{Event, Terminal};

#[test]
fn the_awake_event_round_trips() {
    let event: Event =
        serde_json::from_str(r#"{"event":"server.awake_changed","data":{"awake":true}}"#).unwrap();
    assert_eq!(event, Event::ServerAwakeChanged { awake: true });
    assert_eq!(
        serde_json::to_string(&event).unwrap(),
        r#"{"event":"server.awake_changed","data":{"awake":true}}"#
    );
}

#[test]
fn the_hibernated_event_and_field_round_trip() {
    let event: Event = serde_json::from_str(
        r#"{"event":"terminal.hibernated_changed","data":{"terminal_id":"t1","hibernated":{"agent":"claude","session_id":"s1","since":5}}}"#,
    )
    .unwrap();
    let Event::TerminalHibernatedChanged { hibernated, .. } = &event else {
        panic!("{event:?}");
    };
    assert_eq!(hibernated.as_ref().unwrap().session_id, "s1");
    let cleared: Event = serde_json::from_str(
        r#"{"event":"terminal.hibernated_changed","data":{"terminal_id":"t1"}}"#,
    )
    .unwrap();
    assert!(matches!(
        cleared,
        Event::TerminalHibernatedChanged {
            hibernated: None,
            ..
        }
    ));
    let old: Terminal = serde_json::from_str(
        r#"{"id":"t1","space_id":"s","name":"n","cwd":"/","cols":1,"rows":1,"status":"running"}"#,
    )
    .unwrap();
    assert_eq!(old.hibernated, None);
}

#[test]
fn started_by_is_optional_and_round_trips() {
    use poimen_protocol::TerminalCreate;
    let old: TerminalCreate = serde_json::from_str(r#"{"space_id":"s1"}"#).unwrap();
    assert_eq!(old.started_by, None);
    assert_eq!(serde_json::to_value(&old).unwrap().get("started_by"), None);
    let with: TerminalCreate =
        serde_json::from_str(r#"{"space_id":"s1","started_by":"t1"}"#).unwrap();
    assert_eq!(with.started_by.as_deref(), Some("t1"));
    let t: Terminal = serde_json::from_value(serde_json::json!({
        "id":"t2","space_id":"s1","name":"n","cwd":"/","cols":80,"rows":24,
        "status":"running","started_by":"t1"
    }))
    .unwrap();
    assert_eq!(t.started_by.as_deref(), Some("t1"));
    assert_eq!(serde_json::to_value(&t).unwrap()["started_by"], "t1");
}

#[test]
fn run_task_and_placement_are_optional_and_round_trip() {
    use poimen_protocol::{Placement, TerminalCreate};
    let old: TerminalCreate = serde_json::from_str(r#"{"space_id":"s1"}"#).unwrap();
    assert_eq!((old.run, old.task, old.placement), (None, None, None));
    let json = serde_json::to_value(TerminalCreate::default()).unwrap();
    for key in ["run", "task", "placement"] {
        assert_eq!(json.get(key), None, "{key}");
    }
    let with: TerminalCreate =
        serde_json::from_str(r#"{"space_id":"s1","run":"M016","task":"744","placement":"panel"}"#)
            .unwrap();
    assert_eq!(with.run.as_deref(), Some("M016"));
    assert_eq!(with.task.as_deref(), Some("744"));
    assert_eq!(with.placement, Some(Placement::Panel));
    let t: Terminal = serde_json::from_value(serde_json::json!({
        "id":"t2","space_id":"s1","name":"n","cwd":"/","cols":80,"rows":24,
        "status":"running","run":"M016","task":"744"
    }))
    .unwrap();
    assert_eq!(
        (t.run.as_deref(), t.task.as_deref()),
        (Some("M016"), Some("744"))
    );
    let back = serde_json::to_value(&t).unwrap();
    assert_eq!(
        (&back["run"], &back["task"]),
        (&"M016".into(), &"744".into())
    );
}

#[test]
fn the_agent_report_is_optional_and_round_trips() {
    use poimen_protocol::report::{AgentReport, TerminalReportDone};
    let t: Terminal = serde_json::from_value(serde_json::json!({
        "id":"t2","space_id":"s1","name":"n","cwd":"/","cols":80,"rows":24,"status":"running"
    }))
    .unwrap();
    assert_eq!(t.report, None);
    let t: Terminal = serde_json::from_value(serde_json::json!({
        "id":"t2","space_id":"s1","name":"n","cwd":"/","cols":80,"rows":24,"status":"running",
        "report":{"outcome":"succeeded","summary":"Done.","at":5}
    }))
    .unwrap();
    let report = t.report.unwrap();
    assert_eq!(
        (report.outcome.as_str(), report.at, report.notified),
        ("succeeded", 5, false)
    );
    assert!(report.files.is_empty());
    let json = serde_json::to_value(AgentReport {
        notified: true,
        files: vec!["a".into()],
        ..report
    })
    .unwrap();
    assert_eq!(json["notified"], true);
    assert_eq!(json["files"][0], "a");
    let p: TerminalReportDone =
        serde_json::from_str(r#"{"terminal_id":"t1","outcome":"failed","summary":"x"}"#).unwrap();
    assert!(p.files.is_empty());
    assert_eq!(p.dispatch, None);
}

#[test]
fn the_verify_is_optional_and_round_trips() {
    use poimen_protocol::verify::{Verify, VerifyStatus};
    let shape = serde_json::json!({
        "id":"t2","space_id":"s1","name":"n","cwd":"/","cols":80,"rows":24,"status":"running"
    });
    let t: Terminal = serde_json::from_value(shape).unwrap();
    assert_eq!(t.verify, None);
    assert!(!serde_json::to_string(&t).unwrap().contains("verify"));
    let short = serde_json::json!(
        {"status":"running","command":"make","started_at":5,"timeout_ms":9}
    );
    let verify: Verify = serde_json::from_value(short.clone()).unwrap();
    assert!(verify.pending() && !verify.send_back && !verify.on_demand);
    assert_eq!(serde_json::to_value(&verify).unwrap(), short);
    let full = serde_json::json!({
        "status":"timed_out","command":"make","exit_code":1,"tail":["x"],"terminal":"t3",
        "started_at":5,"ended_at":8,"timeout_ms":9,"dispatch":"d1","send_back":true,
        "returns":2,"return_sent_at":7,"on_demand":true
    });
    let verify: Verify = serde_json::from_value(full.clone()).unwrap();
    assert!(!verify.pending());
    assert_eq!(serde_json::to_value(&verify).unwrap(), full);
    let returned = Verify {
        status: VerifyStatus::Returned,
        ..verify.clone()
    };
    assert!(returned.pending());
    let event = Event::TerminalVerifyChanged {
        terminal_id: "t2".into(),
        verify,
    };
    let wire = serde_json::to_value(&event).unwrap();
    assert_eq!(wire["event"], "terminal.verify_changed");
    assert_eq!(wire["data"]["terminal_id"], "t2");
    assert_eq!(wire["data"]["verify"], full);
    assert_eq!(serde_json::from_value::<Event>(wire).unwrap(), event);
}

#[test]
fn the_dispatch_shapes_parse_and_are_optional() {
    use poimen_protocol::report::{DispatchResult, TerminalDispatch, TerminalReportDone};
    let p: TerminalDispatch = serde_json::from_str(r#"{"terminal_id":"t1"}"#).unwrap();
    assert_eq!(p.terminal_id, "t1");
    let r: DispatchResult = serde_json::from_str(r#"{"dispatch":"d5-1"}"#).unwrap();
    assert_eq!(r.dispatch, "d5-1");
    let p: TerminalReportDone = serde_json::from_str(
        r#"{"terminal_id":"t1","outcome":"failed","summary":"x","dispatch":"d5-1"}"#,
    )
    .unwrap();
    assert_eq!(p.dispatch.as_deref(), Some("d5-1"));
    assert_eq!(serde_json::to_value(&p).unwrap()["dispatch"], "d5-1");
    let t: Terminal = serde_json::from_value(serde_json::json!({
        "id":"t2","space_id":"s1","name":"n","cwd":"/","cols":80,"rows":24,"status":"running",
        "dispatch":"d5-1",
        "report":{"outcome":"succeeded","summary":"Done.","at":5,"dispatch":"d5-1"}
    }))
    .unwrap();
    assert_eq!(t.dispatch.as_deref(), Some("d5-1"));
    assert_eq!(t.report.as_ref().unwrap().dispatch.as_deref(), Some("d5-1"));
    assert_eq!(serde_json::to_value(&t).unwrap()["dispatch"], "d5-1");
    let bare: Terminal = serde_json::from_value(serde_json::json!({
        "id":"t2","space_id":"s1","name":"n","cwd":"/","cols":80,"rows":24,"status":"running"
    }))
    .unwrap();
    assert!(
        serde_json::to_value(&bare)
            .unwrap()
            .get("dispatch")
            .is_none()
    );
}

#[test]
fn the_report_read_params_parse_with_an_optional_dispatch() {
    use poimen_protocol::report::TerminalReportRead;
    let p: TerminalReportRead = serde_json::from_str(r#"{"terminal_id":"t1"}"#).unwrap();
    assert_eq!(p.dispatch, None);
    let p: TerminalReportRead =
        serde_json::from_str(r#"{"terminal_id":"t1","dispatch":"d5-1"}"#).unwrap();
    assert_eq!(p.dispatch.as_deref(), Some("d5-1"));
}

#[test]
fn a_run_worker_parses_with_and_without_session() {
    let w: poimen_protocol::report::Worker = serde_json::from_str(
        r#"{"name":"fix #12","role":"fix","handle":"t9","session":"s-1","future":1}"#,
    )
    .unwrap();
    assert_eq!(w.session.as_deref(), Some("s-1"));
    let w: poimen_protocol::report::Worker =
        serde_json::from_str(r#"{"name":"impl","role":"implement","handle":"t1"}"#).unwrap();
    assert_eq!(w.session, None);
    assert_eq!(
        serde_json::to_string(&w).unwrap(),
        r#"{"name":"impl","role":"implement","handle":"t1"}"#
    );
}

#[test]
fn a_worker_session_parses_with_and_without_cwd() {
    let s: poimen_protocol::report::WorkerSession = serde_json::from_str(
        r#"{"handle":"t9","harness":"claude","id":"s-1","cwd":"/w","future":1}"#,
    )
    .unwrap();
    assert_eq!((s.handle.as_str(), s.cwd.as_str()), ("t9", "/w"));
    let s: poimen_protocol::report::WorkerSession =
        serde_json::from_str(r#"{"handle":"t1","harness":"copilot","id":"c-1"}"#).unwrap();
    assert_eq!(s.cwd, "");
}

#[test]
fn a_verify_on_demand_has_these_shapes() {
    use poimen_protocol::verify::{TerminalVerify, VerifyStart, VerifyStarted};
    let p: TerminalVerify = serde_json::from_str(r#"{"terminal_id":"t1"}"#).unwrap();
    assert_eq!(p.terminal_id, "t1");
    for (state, name) in [
        (VerifyStart::Started, "started"),
        (VerifyStart::None, "none"),
        (VerifyStart::Untrusted, "untrusted"),
        (VerifyStart::Sandboxed, "sandboxed"),
        (VerifyStart::Running, "running"),
    ] {
        let answer: VerifyStarted =
            serde_json::from_value(serde_json::json!({ "state": name })).unwrap();
        assert_eq!((answer.state, answer.terminal.as_deref()), (state, None));
        assert_eq!(
            serde_json::to_value(&answer).unwrap(),
            serde_json::json!({ "state": name })
        );
    }
    let started = serde_json::json!({"state": "started", "terminal": "t2"});
    let answer: VerifyStarted = serde_json::from_value(started.clone()).unwrap();
    assert_eq!(serde_json::to_value(&answer).unwrap(), started);
}
