//! The orchestration skill over the MCP Skills extension (#1303, ADR 0021,
//! `io.modelcontextprotocol/skills`, beta). Behind the setting `mcp.skills` (off by default),
//! `poimen mcp` declares `resources` and the extension and serves the guides compiled into the
//! binary (`crate::skills::GUIDES`, the files of `poimen skills get`): `skills/list`,
//! `skills/get` (frontmatter and a manifest of SHA-256 digest and size per file, computed from
//! the bytes served) and `resources/read`. Nothing is read at run time and no project content is
//! served. This repository is the source of truth for the text.

use super::{Env, error, result};
use crate::skills::{GUIDES, Guide};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;

pub(super) const EXTENSION: &str = "io.modelcontextprotocol/skills";
const INVALID_PARAMS: i64 = -32602;

/// `mcp.skills` of the user config below `home`: on only for `true`. No file, no key, a file that
/// cannot be read or parsed, or a value that is not a boolean is off.
pub fn enabled_in(home: &Path) -> bool {
    std::fs::read_to_string(poimen_core::settings::config_path(home))
        .ok()
        .and_then(|t| poimen_core::jsonc::from_str::<Value>(&t).ok())
        .and_then(|root| root.get("mcp")?.get("skills")?.as_bool())
        .unwrap_or(false)
}

fn on(env: &Env) -> bool {
    env.home.as_deref().is_some_and(enabled_in)
}

/// Adds `resources` and the extension to `capabilities` of `server/discover` when the setting is on.
pub(super) fn declare(env: &Env, capabilities: &mut Value) {
    if on(env) {
        capabilities["resources"] = json!({});
        capabilities["extensions"][EXTENSION] = json!({"directoryRead": false});
    }
}

/// The capabilities of `initialize` (the revisions before `2026-07-28`).
pub(super) fn legacy_capabilities(env: &Env) -> Value {
    let mut c = json!({"tools": {}});
    if on(env) {
        c["resources"] = json!({});
        c["experimental"] = json!({EXTENSION: {"directoryRead": false}});
    }
    c
}

/// Whether `method` is one of the skill methods and the setting is on.
pub(super) fn handles(env: &Env, method: &str) -> bool {
    matches!(
        method,
        "skills/list" | "skills/get" | "resources/list" | "resources/read"
    ) && on(env)
}

/// The files of one served skill: path below `skill://<name>/` and the text.
fn files(g: &Guide) -> Vec<(String, String)> {
    let mut v = vec![(
        "SKILL.md".to_owned(),
        format!(
            "---\nname: {}\ndescription: {}\n---\n\n{}",
            g.skill, g.description, g.text
        ),
    )];
    v.extend(
        g.references
            .iter()
            .map(|(name, text)| (format!("{name}.md"), (*text).to_owned())),
    );
    v
}

fn uri(g: &Guide, path: &str) -> String {
    format!("skill://{}/{path}", g.skill)
}

fn digest(text: &str) -> String {
    let sum = Sha256::digest(text.as_bytes());
    format!(
        "sha256:{}",
        sum.iter().map(|b| format!("{b:02x}")).collect::<String>()
    )
}

fn summary(g: &Guide) -> Value {
    json!({"name": g.skill, "description": g.description, "uri": uri(g, "SKILL.md")})
}

fn detail(g: &Guide) -> Value {
    let manifest: Vec<Value> = files(g)
        .iter()
        .map(|(path, text)| {
            json!({"path": path, "uri": uri(g, path), "digest": digest(text), "size": text.len()})
        })
        .collect();
    let mut d = summary(g);
    d["frontmatter"] = json!({"name": g.skill, "description": g.description});
    d["manifest"] = json!({"files": manifest});
    d
}

/// The guide a `uri` (`skill://<name>/SKILL.md` or any file of it) or a `name` points at.
fn find<'a>(params: &Value) -> Option<&'a Guide> {
    if let Some(name) = params.get("name").and_then(Value::as_str) {
        return GUIDES.iter().find(|g| g.skill == name);
    }
    let u = params.get("uri").and_then(Value::as_str)?;
    GUIDES.iter().find(|g| {
        files(g)
            .iter()
            .any(|(path, _)| uri(g, path) == u && path == "SKILL.md")
    })
}

/// The answer to a skill method; `wrap` adds the fields of the revision.
pub(super) fn answer(id: Value, method: &str, params: &Value, wrap: fn(Value) -> Value) -> Value {
    match method {
        "skills/list" => result(
            id,
            wrap(json!({"skills": GUIDES.iter().map(summary).collect::<Vec<_>>()})),
        ),
        "skills/get" => match find(params) {
            Some(g) => result(id, wrap(detail(g))),
            None => error(id, INVALID_PARAMS, "unknown skill"),
        },
        "resources/list" => {
            let all: Vec<Value> = GUIDES
                .iter()
                .flat_map(|g| {
                    files(g).into_iter().map(move |(path, _)| {
                        json!({"uri": uri(g, &path), "name": path, "mimeType": "text/markdown"})
                    })
                })
                .collect();
            result(id, wrap(json!({"resources": all})))
        }
        _ => {
            let want = params.get("uri").and_then(Value::as_str).unwrap_or("");
            let hit = GUIDES
                .iter()
                .find_map(|g| files(g).into_iter().find(|(path, _)| uri(g, path) == want));
            match hit {
                Some((_, text)) => result(
                    id,
                    wrap(
                        json!({"contents": [{"uri": want, "mimeType": "text/markdown", "text": text}]}),
                    ),
                ),
                None => error(id, INVALID_PARAMS, &format!("unknown resource `{want}`")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setting_is_on_only_for_true() {
        let home = tempfile::tempdir().unwrap();
        assert!(!enabled_in(home.path()));
        let path = poimen_core::settings::config_path(home.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        for (text, want) in [
            (r#"{"mcp":{"skills":true}}"#, true),
            (r#"{"mcp":{"skills":false}}"#, false),
            (r#"{"mcp":{"skills":"yes"}}"#, false),
            (r#"{"mcp":{}}"#, false),
            ("not json", false),
        ] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(enabled_in(home.path()), want, "{text}");
        }
    }

    /// ADR 0039, the fixtures of the app's `settings_compat_tests`; never edited.
    #[test]
    fn mcp_skills_of_an_earlier_release_is_read() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/settings");
        for entry in std::fs::read_dir(dir).unwrap() {
            let fixture = entry.unwrap().path();
            let home = tempfile::tempdir().unwrap();
            let path = poimen_core::settings::config_path(home.path());
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::copy(&fixture, path).unwrap();
            assert!(enabled_in(home.path()), "{}", fixture.display());
        }
    }

    #[test]
    fn the_skill_has_frontmatter_and_the_cli_references() {
        let g = &GUIDES[0];
        let f = files(g);
        assert!(f[0].1.starts_with("---\nname: poimen-orchestrate\n"));
        assert_eq!(f.len(), 1 + g.references.len());
    }
}
