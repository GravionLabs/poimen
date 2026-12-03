//! Tests of the `colorSchema` writes (a child of `settings`, which they use).

use super::*;

fn none() -> Option<String> {
    None
}

#[test]
fn set_color_schema_replaces_a_name_with_a_pair_and_keeps_comments() {
    let text = "{\n  // scheme\n  \"colorSchema\": \"dracula\", /* c */\n  \"theme\": \"dark\"\n}";
    let pair = serde_json::json!({"light": "one-light", "dark": "one-dark"});
    let out = set_color_schema_text(text, &pair).unwrap();
    assert_eq!(
        out,
        "{\n  // scheme\n  \"colorSchema\": {\"dark\":\"one-dark\",\"light\":\"one-light\"}, /* c */\n  \"theme\": \"dark\"\n}"
    );
    let back = set_color_schema_text(&out, &serde_json::json!("vesper")).unwrap();
    assert_eq!(
        back,
        "{\n  // scheme\n  \"colorSchema\": \"vesper\", /* c */\n  \"theme\": \"dark\"\n}"
    );
    let plain = set_color_schema_text("{}", &pair).unwrap();
    assert_eq!(
        resolve(Some(&plain), none).color_schema,
        Some(ColorSchema::Pair {
            light: "one-light".into(),
            dark: "one-dark".into()
        })
    );
    assert!(back.contains("// scheme"));
}

#[test]
fn set_color_schema_inserts_when_missing() {
    let out = set_color_schema_text("{\"theme\":\"dark\"}", &serde_json::json!("vesper")).unwrap();
    assert_eq!(out, "{\n  \"colorSchema\": \"vesper\",\"theme\":\"dark\"}");
}

#[test]
fn set_color_schema_rejects_bad_input() {
    for bad in [
        serde_json::json!(""),
        serde_json::json!(3),
        serde_json::json!({"light": "a"}),
        serde_json::json!({"light": "a", "dark": "b", "x": "c"}),
    ] {
        assert!(set_color_schema_text("{}", &bad).is_err(), "{bad}");
    }
    assert!(set_color_schema_text("[1]", &serde_json::json!("a")).is_err());
}
