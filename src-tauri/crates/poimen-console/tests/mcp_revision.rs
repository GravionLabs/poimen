//! The MCP revisions of `poimen mcp` (#1300, ADR 0021): JSON-RPC lines in, lines out. The tools
//! used here need no server, so the client points at a socket that does not exist.
use std::io::Cursor;

use poimen_client::Client;
use poimen_console::mcp;
use serde_json::{Value, json};

const META: &str = "io.modelcontextprotocol/protocolVersion";

fn run(requests: &[Value]) -> Vec<Value> {
    let client = Client::new(std::path::Path::new(
        "/nonexistent/poimen-mcp-revision.sock",
    ));
    let input: String = requests.iter().map(|r| format!("{r}\n")).collect();
    let mut out = Vec::new();
    mcp::serve(&client, None, Cursor::new(input), &mut out).unwrap();
    String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn request(id: u64, method: &str, version: Option<&str>) -> Value {
    let params = version.map_or(json!({}), |v| json!({"_meta": {META: v}}));
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

#[test]
fn discover_lists_revisions_capabilities_and_cache_fields() {
    let r = &run(&[request(1, "server/discover", Some("2026-07-28"))])[0]["result"];
    assert_eq!(r["supportedVersions"][0], "2026-07-28");
    assert_eq!(r["supportedVersions"][1], "2025-06-18");
    assert_eq!(r["supportedVersions"].as_array().unwrap().len(), 4);
    assert_eq!(r["capabilities"]["tools"], json!({}));
    assert_eq!(r["serverInfo"]["name"], "poimen");
    assert_eq!(r["resultType"], "complete");
    assert!(r["ttlMs"].is_u64());
    assert_eq!(r["cacheScope"], "private");
}

#[test]
fn discover_answers_without_a_revision_too() {
    let r = &run(&[request(1, "server/discover", None)])[0];
    assert!(r["result"]["supportedVersions"].is_array());
}

#[test]
fn a_request_with_the_revision_needs_no_initialize() {
    let r = &run(&[request(1, "tools/list", Some("2026-07-28"))])[0]["result"];
    assert_eq!(r["resultType"], "complete");
    assert!(r["ttlMs"].is_u64());
    assert!(r["cacheScope"].is_string());
    assert_eq!(r["tools"][0]["name"], "list_spaces");
}

#[test]
fn the_tool_order_is_fixed() {
    let names = |r: &Value| -> Vec<String> {
        r["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect()
    };
    let a = run(&[request(1, "tools/list", Some("2026-07-28"))]);
    let b = run(&[request(1, "tools/list", Some("2026-07-28"))]);
    assert_eq!(names(&a[0]), names(&b[0]));
}

#[test]
fn a_tool_result_carries_result_type() {
    let call = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "whoami", "arguments": {}, "_meta": {META: "2026-07-28"}}});
    let r = &run(&[call])[0]["result"];
    assert_eq!(r["resultType"], "complete");
    assert_eq!(r["structuredContent"]["in_poimen"], false);
}

#[test]
fn an_unknown_revision_is_unsupported_protocol_version() {
    let r = &run(&[request(1, "tools/list", Some("2099-01-01"))])[0];
    assert_eq!(r["error"]["code"], -32022);
    assert_eq!(r["error"]["data"]["supported"][0], "2026-07-28");
}

#[test]
fn ping_is_gone_in_the_new_revision() {
    let r = &run(&[request(1, "ping", Some("2026-07-28"))])[0];
    assert_eq!(r["error"]["code"], -32601);
}

#[test]
fn old_clients_keep_initialize_and_ping() {
    for v in ["2025-06-18", "2025-03-26", "2024-11-05"] {
        let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": v, "capabilities": {}}});
        let out = run(&[
            init,
            request(2, "ping", None),
            request(3, "tools/list", None),
        ]);
        assert_eq!(out[0]["result"]["protocolVersion"], v);
        assert!(out[0]["result"].get("resultType").is_none());
        assert_eq!(out[1]["result"], json!({}));
        assert!(out[2]["result"].get("resultType").is_none());
    }
}

#[test]
fn a_newer_client_version_falls_back_to_the_newest_old_revision() {
    let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"protocolVersion": "2025-11-25", "capabilities": {}}});
    assert_eq!(run(&[init])[0]["result"]["protocolVersion"], "2025-06-18");
}
