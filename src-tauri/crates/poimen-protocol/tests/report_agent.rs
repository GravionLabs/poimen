//! Wire shape of `terminal.report_agent` and of the `agent` of a terminal.

use poimen_protocol::{AgentStatus, Terminal, TerminalReportAgent, TerminalReportModel};
use serde_json::json;

#[test]
fn report_agent_params_and_the_terminal_agent_wire_shape() {
    let p: TerminalReportAgent =
        serde_json::from_value(json!({"terminal_id":"t1","seq":5,"status":"gone"})).unwrap();
    assert_eq!(p.status, AgentStatus::Gone);
    assert_eq!((p.agent, p.session_id, p.message), (None, None, None));
    let p: TerminalReportAgent = serde_json::from_value(
        json!({"terminal_id":"t1","seq":6,"status":"blocked","message":"Allow Bash?"}),
    )
    .unwrap();
    assert_eq!(p.message.as_deref(), Some("Allow Bash?"));
    assert!(!p.message_fallback);
    // A stand-in text (#984) is on the wire only when set.
    let p: TerminalReportAgent = serde_json::from_value(
        json!({"terminal_id":"t1","seq":7,"status":"blocked","message":"Bash: ls","message_fallback":true}),
    )
    .unwrap();
    assert!(p.message_fallback);
    assert_eq!(serde_json::to_value(&p).unwrap()["message_fallback"], true);
    let plain: TerminalReportAgent =
        serde_json::from_value(json!({"terminal_id":"t1","seq":8,"status":"error"})).unwrap();
    assert_eq!(plain.status, AgentStatus::Error);
    assert!(
        serde_json::to_value(&plain)
            .unwrap()
            .get("message_fallback")
            .is_none()
    );
    let t: Terminal = serde_json::from_value(json!({"id":"t1","space_id":"s1","name":"n",
        "cwd":"/","cols":80,"rows":24,"status":"running",
        "agent":{"status":"working","agent":"claude","session_id":"abc"}}))
    .unwrap();
    assert_eq!(t.agent.unwrap().session_id.as_deref(), Some("abc"));
}

#[test]
fn the_model_is_additive_on_the_report_and_on_the_agent() {
    // An older client sends none: the field defaults and stays off the wire.
    let old: TerminalReportAgent =
        serde_json::from_value(json!({"terminal_id":"t1","seq":1,"status":"idle"})).unwrap();
    assert_eq!(old.model, None);
    assert!(serde_json::to_value(&old).unwrap().get("model").is_none());
    let p: TerminalReportAgent = serde_json::from_value(
        json!({"terminal_id":"t1","seq":2,"status":"idle","model":"claude-opus-5-5"}),
    )
    .unwrap();
    assert_eq!(p.model.as_deref(), Some("claude-opus-5-5"));
    // A model switch is its own request (`terminal.report_model`).
    let m: TerminalReportModel =
        serde_json::from_value(json!({"terminal_id":"t1","seq":3,"model":"claude-sonnet-5-5"}))
            .unwrap();
    assert_eq!(m.model, "claude-sonnet-5-5");
    assert_eq!(
        serde_json::to_value(&m).unwrap(),
        json!({"terminal_id":"t1","seq":3,"model":"claude-sonnet-5-5"})
    );
    // An older server's terminal has no model; a newer one's carries it.
    let t: Terminal = serde_json::from_value(json!({"id":"t1","space_id":"s1","name":"n",
        "cwd":"/","cols":80,"rows":24,"status":"running",
        "agent":{"status":"idle","agent":"claude"}}))
    .unwrap();
    assert_eq!(t.agent.unwrap().model, None);
    let t: Terminal = serde_json::from_value(json!({"id":"t1","space_id":"s1","name":"n",
        "cwd":"/","cols":80,"rows":24,"status":"running",
        "agent":{"status":"idle","agent":"claude","model":"claude-opus-5-5"}}))
    .unwrap();
    let agent = t.agent.unwrap();
    assert_eq!(agent.model.as_deref(), Some("claude-opus-5-5"));
    assert_eq!(
        serde_json::to_value(&agent).unwrap()["model"],
        "claude-opus-5-5"
    );
}
