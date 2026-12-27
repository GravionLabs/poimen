//! The parameters of the MCP tools: a tool refuses one it does not know and names it. The check
//! comes before the server is asked, so no server runs here.

use poimen_client::Client;
use poimen_console::mcp;
use serde_json::{Map, Value, json};

/// The tools whose parameters the guide and their schema are compared for.
const TOOLS: [&str; 6] = [
    "start_agent",
    "prompt_agent",
    "wait_agent",
    "report_done",
    "read_agent",
    "list_terminals",
];

fn answer(method: &str, params: Value) -> Value {
    // A relative path that nothing creates.
    let client = Client::new("poimen-mcp-none/x.sock");
    let env = mcp::Env {
        terminal_id: None,
        home: None,
        confirm_wait: mcp::CONFIRM_WAIT,
        events_dir: None,
    };
    let message = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    mcp::handle(&client, &env, &message).unwrap()["result"].clone()
}

/// The text of the tool error of the call.
fn refusal(tool: &str, args: Value) -> String {
    let result = answer("tools/call", json!({"name": tool, "arguments": args}));
    assert_eq!(result["isError"], true, "{tool}: {result}");
    result["content"][0]["text"].as_str().unwrap().to_owned()
}

fn schema(tool: &str) -> Value {
    let tools = answer("tools/list", json!({}))["tools"].clone();
    let found = tools.as_array().unwrap().iter().find(|t| t["name"] == tool);
    found.unwrap()["inputSchema"].clone()
}

#[test]
fn start_agent_refuses_an_unknown_parameter() {
    let args = json!({"harness": "claude", "effort": "high"});
    assert_eq!(refusal("start_agent", args), "unknown parameter `effort`");
}

#[test]
fn start_agent_refuses_an_unknown_key_of_worktree() {
    let args = json!({"harness": "claude", "worktree": {"branch": "a", "base": "b"}});
    assert_eq!(
        refusal("start_agent", args),
        "unknown parameter `worktree.base`"
    );
}

#[test]
fn prompt_agent_refuses_an_unknown_parameter() {
    for args in [
        json!({"terminal": "t", "text": "go", "wait": true}),
        json!({"to": "@all", "text": "go", "wait": true}),
    ] {
        assert_eq!(refusal("prompt_agent", args), "unknown parameter `wait`");
    }
}

#[test]
fn wait_agent_refuses_an_unknown_parameter() {
    let args = json!({"terminal": "t", "timeout": 1});
    assert_eq!(refusal("wait_agent", args), "unknown parameter `timeout`");
}

#[test]
fn report_done_refuses_an_unknown_parameter() {
    let args = json!({"outcome": "succeeded", "summary": "done", "file": "a"});
    assert_eq!(refusal("report_done", args), "unknown parameter `file`");
}

#[test]
fn read_agent_refuses_an_unknown_parameter() {
    let args = json!({"terminal": "t", "lines": 5});
    assert_eq!(refusal("read_agent", args), "unknown parameter `lines`");
}

#[test]
fn list_terminals_refuses_an_unknown_parameter() {
    let args = json!({"space_id": "s"});
    assert_eq!(
        refusal("list_terminals", args),
        "unknown parameter `space_id`"
    );
}

#[test]
fn a_tool_without_parameters_refuses_one() {
    for tool in ["whoami", "list_spaces"] {
        assert_eq!(
            refusal(tool, json!({"space": "s"})),
            "unknown parameter `space`"
        );
        assert_eq!(schema(tool)["additionalProperties"], false, "{tool}");
    }
}

#[test]
fn every_parameter_of_a_schema_is_accepted() {
    for tool in TOOLS {
        let schema = schema(tool);
        assert_eq!(schema["additionalProperties"], false, "{tool}");
        let args: Map<String, Value> = schema["properties"]
            .as_object()
            .unwrap()
            .keys()
            .map(|k| (k.clone(), Value::Null))
            .collect();
        let result = answer("tools/call", json!({"name": tool, "arguments": args}));
        let text = result["content"][0]["text"].as_str().unwrap();
        assert!(!text.contains("unknown parameter"), "{tool}: {text}");
    }
    let worktree = schema("start_agent")["properties"]["worktree"].clone();
    assert_eq!(worktree["additionalProperties"], false);
    let keys: Map<String, Value> = worktree["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(|k| (k.clone(), json!("x")))
        .collect();
    let text = refusal(
        "start_agent",
        json!({"harness": "claude", "worktree": keys}),
    );
    assert!(!text.contains("unknown parameter"), "{text}");
}

#[test]
fn the_guide_names_every_parameter_of_the_schemas() {
    let guide = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../site/guide/mcp.md");
    let guide = std::fs::read_to_string(guide).unwrap();
    for tool in TOOLS {
        let row = format!("| `{tool}` |");
        let row = guide.lines().find(|l| l.starts_with(&row)).unwrap();
        // The second cell; every name in it is in backticks, an optional one with `?`.
        let cell = row.split('|').nth(2).unwrap();
        let mut documented: Vec<&str> = cell
            .split('`')
            .skip(1)
            .step_by(2)
            .map(|name| name.trim_end_matches('?'))
            .collect();
        documented.sort_unstable();
        let schema = schema(tool);
        let mut known: Vec<&str> = schema["properties"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        known.sort_unstable();
        assert_eq!(documented, known, "{tool}");
    }
}
