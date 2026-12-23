//! What is left of settings poimen no longer reads.

use serde_json::Value;

/// The keys of an older config that poimen ignores since the herdr backend is gone (#174): the
/// `backend` and `herdr` settings and `colorSchema: "herdr"`. Each one is named once in a log
/// line; none is an error.
pub fn ignored_herdr_keys(text: &str) -> Vec<&'static str> {
    let Ok(Value::Object(root)) = poimen_core::jsonc::from_str::<Value>(text) else {
        return Vec::new();
    };
    let mut keys = Vec::new();
    if root.contains_key("backend") {
        keys.push("backend");
    }
    if root.contains_key("herdr") {
        keys.push("herdr");
    }
    if root
        .get("colorSchema")
        .and_then(Value::as_str)
        .map(str::trim)
        == Some("herdr")
    {
        keys.push("colorSchema \"herdr\"");
    }
    keys
}
