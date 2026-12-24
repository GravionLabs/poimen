//! The orchestration skill over the MCP Skills extension (#1303, ADR 0021): JSON-RPC lines of
//! `poimen mcp` with `mcp.skills` on and off. No server is needed.
use std::io::Cursor;
use std::path::Path;

use poimen_client::Client;
use poimen_console::mcp;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const META: &str = "io.modelcontextprotocol/protocolVersion";

fn home(setting: Option<bool>) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    if let Some(on) = setting {
        let path = poimen_core::settings::config_path(home.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, json!({"mcp": {"skills": on}}).to_string()).unwrap();
    }
    home
}

fn run(home: &Path, requests: &[(&str, Value)]) -> Vec<Value> {
    let client = Client::new(Path::new("/nonexistent/poimen-mcp-skills.sock"));
    let env = mcp::Env {
        terminal_id: None,
        home: Some(home.to_path_buf()),
        confirm_wait: mcp::CONFIRM_WAIT,
        events_dir: None,
    };
    let input: String = requests
        .iter()
        .enumerate()
        .map(|(i, (method, params))| {
            let mut params = params.clone();
            params["_meta"] = json!({META: "2026-07-28"});
            format!(
                "{}\n",
                json!({"jsonrpc": "2.0", "id": i, "method": method, "params": params})
            )
        })
        .collect();
    let mut out = Vec::new();
    mcp::serve_with(&client, &env, Cursor::new(input), &mut out).unwrap();
    String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

const URI: &str = "skill://poimen-orchestrate/SKILL.md";

#[test]
fn off_by_default_declares_and_serves_nothing() {
    for h in [home(None), home(Some(false))] {
        let r = run(
            h.path(),
            &[
                ("server/discover", json!({})),
                ("skills/list", json!({})),
                ("resources/read", json!({"uri": URI})),
            ],
        );
        let caps = &r[0]["result"]["capabilities"];
        assert!(caps.get("resources").is_none());
        assert!(
            caps["extensions"]
                .get("io.modelcontextprotocol/skills")
                .is_none()
        );
        assert_eq!(r[1]["error"]["code"], -32601);
        assert_eq!(r[2]["error"]["code"], -32601);
    }
}

#[test]
fn on_declares_resources_and_the_extension() {
    let h = home(Some(true));
    let r = run(h.path(), &[("server/discover", json!({}))]);
    let caps = &r[0]["result"]["capabilities"];
    assert_eq!(caps["resources"], json!({}));
    assert_eq!(
        caps["extensions"]["io.modelcontextprotocol/skills"],
        json!({"directoryRead": false})
    );
}

#[test]
fn list_get_and_read_agree_on_the_bytes() {
    let h = home(Some(true));
    let r = run(
        h.path(),
        &[
            ("skills/list", json!({})),
            ("skills/get", json!({"uri": URI})),
        ],
    );
    assert_eq!(r[0]["result"]["skills"][0]["uri"], URI);
    let got = &r[1]["result"];
    assert_eq!(got["name"], "poimen-orchestrate");
    assert_eq!(got["frontmatter"]["name"], "poimen-orchestrate");
    let files = got["manifest"]["files"].as_array().unwrap();
    assert!(files.len() > 1);
    let reads: Vec<(&str, Value)> = files
        .iter()
        .map(|f| ("resources/read", json!({"uri": f["uri"]})))
        .collect();
    for (file, reply) in files.iter().zip(run(h.path(), &reads)) {
        let text = reply["result"]["contents"][0]["text"].as_str().unwrap();
        assert_eq!(file["size"], text.len());
        let sum: String = Sha256::digest(text.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(file["digest"], format!("sha256:{sum}"));
    }
    let skill = run(h.path(), &[("resources/read", json!({"uri": URI}))]);
    let text = skill[0]["result"]["contents"][0]["text"].as_str().unwrap();
    assert!(text.starts_with("---\nname: poimen-orchestrate\ndescription: "));
}

#[test]
fn an_unknown_uri_is_invalid_params() {
    let h = home(Some(true));
    let r = run(
        h.path(),
        &[
            ("skills/get", json!({"uri": "skill://nope/SKILL.md"})),
            ("resources/read", json!({"uri": "file:///etc/passwd"})),
            (
                "resources/read",
                json!({"uri": "skill://poimen-orchestrate/../x.md"}),
            ),
        ],
    );
    for reply in r {
        assert_eq!(reply["error"]["code"], -32602);
    }
}

#[test]
fn the_cli_and_mcp_list_the_same_skills() {
    let h = home(Some(true));
    let r = run(h.path(), &[("skills/list", json!({}))]);
    let mcp_names: Vec<&str> = r[0]["result"]["skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    let cli_names: Vec<&str> = poimen_console::skills::GUIDES
        .iter()
        .map(|g| g.skill)
        .collect();
    assert_eq!(mcp_names, cli_names);
}
