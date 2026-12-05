use serde_json::{Value, json};

#[test]
fn settings_export_leaves_out_source_roots() {
    let text = r#"{ "theme": "dark", "sourceRoots": [{ "path": "/src", "provider": "github", "url": "https://github.com/acme" }] }"#;
    let out = crate::settings_transfer::export_text(Some(text)).unwrap();
    let out: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(out, json!({ "theme": "dark" }));
}
