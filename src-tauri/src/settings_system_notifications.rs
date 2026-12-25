//! `notifications`: which status changes of agents the app shows as system notifications; the
//! loader is `settings::resolve`, the app's frontend sends them.

use serde::Serialize;
use serde_json::Value;

/// The switches of `notifications`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemNotifications {
    /// `false` turns every system notification off.
    pub enabled: bool,
    pub blocked: bool,
    pub error: bool,
    pub done: bool,
    /// The text of a blocked notification also carries the question of the agent.
    pub show_question: bool,
}

impl Default for SystemNotifications {
    fn default() -> Self {
        Self {
            enabled: true,
            blocked: true,
            error: true,
            done: false,
            show_question: false,
        }
    }
}

/// Reads `notifications` of the settings `root`; a value of the wrong kind warns and keeps its
/// default.
pub(super) fn from_root(root: &Value, warnings: &mut Vec<String>) -> SystemNotifications {
    let mut out = SystemNotifications::default();
    let Some(value) = root.get("notifications") else {
        return out;
    };
    let Some(object) = value.as_object() else {
        warnings.push("notifications must be an object".into());
        return out;
    };
    for (key, field) in [
        ("enabled", &mut out.enabled),
        ("blocked", &mut out.blocked),
        ("error", &mut out.error),
        ("done", &mut out.done),
        ("showQuestion", &mut out.show_question),
    ] {
        match object.get(key) {
            None => {}
            Some(Value::Bool(set)) => *field = *set,
            Some(_) => warnings.push(format!("notifications.{key} must be true or false")),
        }
    }
    out
}

/// Returns `text` with `notifications.<key>` set to `on`, touching nothing else. `key` is one of
/// the switches of [`SystemNotifications`], in the spelling of the file.
pub fn set_text(text: &str, key: &str, on: bool) -> Result<String, String> {
    if !["enabled", "blocked", "error", "done", "showQuestion"].contains(&key) {
        return Err(format!("notifications has no switch {key:?}"));
    }
    poimen_core::settings::set_path_text(text, &["notifications", key], &on.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::resolve;
    use serde_json::json;

    fn read(root: Value) -> (SystemNotifications, Vec<String>) {
        let mut warnings = Vec::new();
        let read = from_root(&root, &mut warnings);
        (read, warnings)
    }

    #[test]
    fn blocked_and_failed_agents_notify_without_any_setting() {
        let default = SystemNotifications {
            enabled: true,
            blocked: true,
            error: true,
            done: false,
            show_question: false,
        };
        for root in [json!({}), json!({ "notifications": {} })] {
            assert_eq!(read(root), (default.clone(), Vec::new()));
        }
        assert_eq!(resolve(None, || None).system_notifications, default);
    }

    #[test]
    fn every_key_is_read_and_unknown_ones_are_ignored() {
        let text = r#"{"notifications":{"enabled":false,"blocked":false,"error":false,
            "done":true,"showQuestion":true,"later":1}}"#;
        let settings = resolve(Some(text), || None);
        assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
        assert_eq!(
            settings.system_notifications,
            SystemNotifications {
                enabled: false,
                blocked: false,
                error: false,
                done: true,
                show_question: true,
            }
        );
    }

    #[test]
    fn a_key_left_from_before_counts_again_and_a_wrong_value_warns() {
        let (read_, warnings) =
            read(json!({ "notifications": { "blocked": false, "done": "no" } }));
        assert!(!read_.blocked);
        assert!(!read_.done);
        assert_eq!(warnings, ["notifications.done must be true or false"]);
    }

    #[test]
    fn a_wrong_value_keeps_the_default_of_its_key() {
        let all = json!({ "notifications": {
            "enabled": 0, "blocked": null, "error": "x", "done": 1, "showQuestion": [],
        } });
        let (read_, warnings) = read(all);
        assert_eq!(read_, SystemNotifications::default());
        assert_eq!(warnings.len(), 5, "{warnings:?}");
        let (read_, warnings) = read(json!({ "notifications": false }));
        assert_eq!(read_, SystemNotifications::default());
        assert_eq!(warnings, ["notifications must be an object"]);
    }

    #[test]
    fn set_text_writes_only_the_key_and_the_loader_reads_it_back() {
        let text =
            "{\n  // mine\n  \"theme\": \"dark\",\n  \"notifications\": { \"blocked\": false }\n}";
        let out = set_text(text, "done", true).unwrap();
        assert!(out.contains("// mine"), "{out}");
        assert!(!out.contains("enabled"), "{out}");
        let back = resolve(Some(&out), || None);
        assert_eq!(back.theme, "dark");
        assert!(!back.system_notifications.blocked);
        assert!(back.system_notifications.done);
        let again = set_text(&out, "done", false).unwrap();
        assert_eq!(again, out.replace("\"done\": true", "\"done\": false"));
        for key in ["enabled", "blocked", "error", "showQuestion"] {
            let out = set_text("{}", key, false).unwrap();
            let read: Value = serde_json::from_str(&out).unwrap();
            assert_eq!(read, json!({ "notifications": { key: false } }));
        }
    }

    #[test]
    fn set_text_refuses_another_key_and_a_notifications_that_is_no_object() {
        assert!(set_text("{}", "sound", true).is_err());
        assert!(set_text("{}", "show_question", true).is_err());
        let error = set_text("{\"notifications\": false}", "done", true).unwrap_err();
        assert_eq!(error, "notifications in config.json is not an object");
    }

    #[test]
    fn it_is_sent_to_the_frontend_in_the_spelling_of_the_file() {
        let sent = serde_json::to_value(resolve(None, || None)).unwrap();
        assert_eq!(
            sent["systemNotifications"],
            json!({ "enabled": true, "blocked": true, "error": true, "done": false,
                "showQuestion": false })
        );
    }
}
