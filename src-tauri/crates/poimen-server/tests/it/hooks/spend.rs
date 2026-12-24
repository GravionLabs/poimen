//! The opencode plugin reports the cost of a message (#1809): the installed file in Node, with a
//! stand-in for `poimen-server` that writes down what it gets.

use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use poimen_client::protocol::Channel;
use poimen_server::opencode;
use serde_json::{Value, json};

use super::Env;

#[test]
fn the_plugin_reports_a_completed_message_once() {
    let env = Env::new("spend");
    let sent = env.dir.join("sent");
    let exe = env.dir.join("stand-in");
    std::fs::write(
        &exe,
        format!("#!/bin/sh\n{{ cat; echo; }} >> '{}'\n", sent.display()),
    )
    .unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    let plugin = env.dir.join("plugin.mjs");
    opencode::install(&plugin, &exe, Channel::Stable, None).unwrap();

    let updated = |id: &str, cost: Value, completed: Option<u64>| {
        let mut info = json!({"id": id, "sessionID": "ses_1", "role": "assistant",
            "parentID": "msg_0", "providerID": "anthropic", "time": {"created": 5}});
        if !cost.is_null() {
            info["cost"] = cost;
        }
        if let Some(at) = completed {
            info["time"]["completed"] = json!(at);
        }
        json!({"type": "message.updated", "properties": {"info": info}})
    };
    let mut events = vec![
        // The session of a subagent.
        json!({"type": "session.created", "properties": {"info": {"id": "ses_1", "parentID": "ses_0"}}}),
        updated("msg_1", json!(0), None),
        updated("msg_1", json!(0.1), None),
        updated("msg_1", json!(0.25), Some(9)),
        updated("msg_1", json!(0.25), Some(9)),
        // A fork copies a completed message under a new id.
        updated("msg_2", json!(0.25), Some(9)),
        json!({"type": "message.updated", "properties": {"info": {"id": "msg_3", "role": "user", "time": {"created": 5}}}}),
    ];
    // No cost, a negative one, and `1e999`, which is Infinity in JavaScript.
    for (id, cost) in [
        ("msg_4", Value::Null),
        ("msg_5", json!(-1)),
        ("msg_6", json!("INFINITE")),
    ] {
        events.push(updated(id, json!(0), None));
        events.push(updated(id, cost, Some(9)));
    }
    let events = json!(events).to_string().replace("\"INFINITE\"", "1e999");
    let driver = env.dir.join("driver.mjs");
    std::fs::write(
        &driver,
        format!(
            "import {{ PoimenAgentState }} from './plugin.mjs';\n\
             const hooks = await PoimenAgentState();\n\
             for (const event of {events}) await hooks.event({{ event }});\n"
        ),
    )
    .unwrap();
    let out = Command::new("node")
        .arg(&driver)
        .env("POIMEN_TERMINAL_ID", "t1")
        .output()
        .expect("node runs the plugin");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let lines: Vec<Value> = std::fs::read_to_string(&sent)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(
        lines,
        [
            json!({"event": "poimen.start"}),
            json!({"event": "message.completed", "message_id": "msg_1", "provider": "anthropic",
                "cost": 0.25, "completed_at": 9}),
            json!({"event": "poimen.exit"}),
        ]
    );
}
