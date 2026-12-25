//! The resource use of terminals through `get_terminal` and `list_terminals` (#1610) against a
//! fake server on a temporary socket, so memory and CPU values are exact. Unix-only.
#![cfg(unix)]

use std::io::{BufRead, BufReader, Cursor, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::thread;

use poimen_client::Client;
use poimen_console::mcp;
use serde_json::{Value, json};

const PROCESS: &str = r#"{"pid":11,"ppid":10,"command":"node","memory_bytes":8192,"memory_kind":"pss","cpu_percent":2.5}"#;

/// Answers `terminal.list` with a terminal with values (`t1`, in `s1`), one without (`t2`, in
/// `s1`) and one in `s2`; `terminal.processes` and `terminal.resources` per `modern`.
fn fake_server(path: &Path, modern: bool) {
    let listener = UnixListener::bind(path).unwrap();
    thread::spawn(move || {
        while let Ok((conn, _)) = listener.accept() {
            thread::spawn(move || {
                let mut out = conn.try_clone().unwrap();
                for line in BufReader::new(conn).lines() {
                    let Ok(line) = line else { return };
                    let req: Value = serde_json::from_str(&line).unwrap();
                    let id = req["params"]["terminal_id"].as_str().unwrap_or("");
                    let answer = match req["method"].as_str().unwrap() {
                        "terminal.list" => {
                            let want = req["params"]["space_id"].as_str();
                            let mut all = json!([
                                {"id": "t1", "space_id": "s1", "name": "a", "cwd": "/w",
                                 "cols": 80, "rows": 24, "status": "running",
                                 "memory_bytes": 4096, "memory_kind": "pss", "cpu_percent": 3},
                                {"id": "t2", "space_id": "s1", "name": "b", "cwd": "/w",
                                 "cols": 80, "rows": 24, "status": "running"},
                                {"id": "t3", "space_id": "s2", "name": "c", "cwd": "/w",
                                 "cols": 80, "rows": 24, "status": "running"}]);
                            all.as_array_mut()
                                .unwrap()
                                .retain(|t| want.is_none_or(|w| t["space_id"] == w));
                            ok(&req, json!({"terminals": all}))
                        }
                        "terminal.processes" | "terminal.resources" if !modern => {
                            json!({"id": req["id"], "error": {"code": "unknown_method",
                                "message": "unknown method"}})
                        }
                        "terminal.processes" if id == "t1" => ok(
                            &req,
                            json!({"processes": [serde_json::from_str::<Value>(PROCESS).unwrap()]}),
                        ),
                        "terminal.processes" => ok(&req, json!({"processes": []})),
                        "terminal.resources" if id == "t1" => ok(
                            &req,
                            json!({
                            "interval_ms": 10000, "capacity": 60, "samples": [],
                            "memory_peak": {"at_ms": 5, "memory_bytes": 8192,
                                "memory_kind": "pss", "cpu_percent": 2.5,
                                "processes": [serde_json::from_str::<Value>(PROCESS).unwrap()]},
                            "cpu_peak": null}),
                        ),
                        "terminal.resources" => ok(
                            &req,
                            json!({
                            "interval_ms": 10000, "capacity": 60, "samples": [],
                            "memory_peak": null, "cpu_peak": null}),
                        ),
                        _ => ok(&req, Value::Null),
                    };
                    if writeln!(out, "{answer}").is_err() {
                        return;
                    }
                }
            });
        }
    });
}

fn ok(req: &Value, result: Value) -> Value {
    json!({"id": req["id"], "result": result})
}

fn call(client: &Client, name: &str, args: Value) -> Value {
    let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": name, "arguments": args}});
    let mut out = Vec::new();
    mcp::serve(client, None, Cursor::new(format!("{msg}\n")), &mut out).unwrap();
    let line = String::from_utf8(out).unwrap();
    let v: Value = serde_json::from_str(line.lines().next().unwrap()).unwrap();
    assert!(v["result"].get("isError").is_none(), "{v}");
    v["result"]["structuredContent"].clone()
}

fn client(name: &str, modern: bool) -> (tempfile::TempDir, Client) {
    let dir = tempfile::Builder::new()
        .prefix(&format!("pr-{name}-"))
        .tempdir_in(crate::server_dir::test_tmpdir::base())
        .unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let path = dir.path().join("s.sock");
    fake_server(&path, modern);
    (dir, Client::new(&path))
}

#[test]
fn list_terminals_has_the_values_only_where_the_server_reports_them() {
    let (_dir, c) = client("list", true);
    let v = call(&c, "list_terminals", json!({}));
    let t = v["terminals"].as_array().unwrap();
    assert_eq!(t[0]["memory_bytes"], 4096);
    assert_eq!(t[0]["memory_kind"], "pss");
    assert_eq!(t[0]["cpu_percent"], 3);
    for bare in &t[1..] {
        for key in ["memory_bytes", "memory_kind", "cpu_percent"] {
            assert!(bare.get(key).is_none(), "{key} in {bare}");
        }
    }
    assert!(v.get("totals").is_none());
}

#[test]
fn a_space_has_the_totals_of_what_its_terminals_report() {
    let (_dir, c) = client("totals", true);
    let v = call(&c, "list_terminals", json!({"space": "s1"}));
    assert_eq!(
        v["totals"],
        json!({"memory_bytes": 4096, "memory_kind": "pss", "cpu_percent": 3})
    );
    let v = call(&c, "list_terminals", json!({"space": "s2"}));
    assert!(v.get("totals").is_none(), "{v}");
}

#[test]
fn get_terminal_has_the_processes_and_the_last_peak() {
    let (_dir, c) = client("detail", true);
    let v = call(&c, "get_terminal", json!({"terminal": "t1"}));
    assert_eq!(v["memory_bytes"], 4096);
    assert_eq!(v["processes"][0]["command"], "node");
    assert_eq!(v["memory_peak"]["memory_bytes"], 8192);
    assert_eq!(v["memory_peak"]["processes"][0]["pid"], 11);
    assert!(v.get("cpu_peak").is_none(), "{v}");
}

#[test]
fn a_terminal_without_values_has_no_resource_keys() {
    let (_dir, c) = client("bare", true);
    let v = call(&c, "get_terminal", json!({"terminal": "t2"}));
    for key in [
        "memory_bytes",
        "memory_kind",
        "cpu_percent",
        "processes",
        "memory_peak",
        "cpu_peak",
    ] {
        assert!(v.get(key).is_none(), "{key} in {v}");
    }
    assert_eq!(v["id"], "t2");
}

#[test]
fn an_older_server_leaves_the_detail_keys_out_without_an_error() {
    let (_dir, c) = client("old", false);
    let v = call(&c, "get_terminal", json!({"terminal": "t1"}));
    assert_eq!(v["memory_bytes"], 4096);
    for key in ["processes", "memory_peak", "cpu_peak"] {
        assert!(v.get(key).is_none(), "{key} in {v}");
    }
}
