//! The user setting of the worktree start rule (ADR 0026, #1554): `agents.worktreeStarts`
//! (`allow` or `ask`; absent until the user chose) and `agents.worktreeStartLimit`, and the switch
//! of ADR 0034, `agents.crossSpaceStarts` (`allow` or `ask`).

use std::path::Path;

use poimen_protocol::{WORKTREE_START_DEFAULT_LIMIT, WorktreeStartMode};
use serde_json::Value;

use crate::settings::{config_path, save_with, set_path_text};

/// The setting as the config says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorktreeRuleSetting {
    pub mode: WorktreeStartMode,
    pub limit: u32,
    /// `agents.crossSpaceStarts` is `"allow"` (ADR 0034); anything else asks per call.
    pub cross_space: bool,
}

impl Default for WorktreeRuleSetting {
    fn default() -> Self {
        Self {
            mode: WorktreeStartMode::Unset,
            limit: WORKTREE_START_DEFAULT_LIMIT,
            cross_space: false,
        }
    }
}

/// The setting of the config text. A value that is not `allow` or `ask`, and a config that does
/// not parse, ask per call: only a clear `allow` ever starts an agent without a question. A limit
/// that is no whole number of at least 1 is the default.
pub fn from_text(text: &str) -> WorktreeRuleSetting {
    let ask = WorktreeRuleSetting {
        mode: WorktreeStartMode::Ask,
        ..Default::default()
    };
    let Ok(root) = crate::jsonc::from_str::<Value>(text) else {
        return ask;
    };
    let agents = root.get("agents");
    let mode = match agents.and_then(|a| a.get("worktreeStarts")) {
        None | Some(Value::Null) => WorktreeStartMode::Unset,
        Some(v) if v == "allow" => WorktreeStartMode::Allow,
        Some(_) => WorktreeStartMode::Ask,
    };
    let limit = agents
        .and_then(|a| a.get("worktreeStartLimit"))
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n >= 1)
        .unwrap_or(WORKTREE_START_DEFAULT_LIMIT);
    let cross_space = agents
        .and_then(|a| a.get("crossSpaceStarts"))
        .is_some_and(|v| v == "allow");
    WorktreeRuleSetting {
        mode,
        limit,
        cross_space,
    }
}

/// The setting of `config.json` below `home`, read now; no file is the unchosen default, a file
/// that cannot be read asks per call.
pub fn load(home: &Path) -> WorktreeRuleSetting {
    match std::fs::read_to_string(config_path(home)) {
        Ok(text) => from_text(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => WorktreeRuleSetting::default(),
        Err(_) => WorktreeRuleSetting {
            mode: WorktreeStartMode::Ask,
            ..Default::default()
        },
    }
}

/// `text` with the choice (`allow`), the limit and the cross-space switch that are given set,
/// touching nothing else.
pub fn set_text(
    text: &str,
    allow: Option<bool>,
    limit: Option<u32>,
    cross_space: Option<bool>,
) -> Result<String, String> {
    let mut text = text.to_owned();
    if let Some(on) = cross_space {
        let value = if on { "\"allow\"" } else { "\"ask\"" };
        text = set_path_text(&text, &["agents", "crossSpaceStarts"], value)?;
    }
    if let Some(allow) = allow {
        let mode = if allow { "\"allow\"" } else { "\"ask\"" };
        text = set_path_text(&text, &["agents", "worktreeStarts"], mode)?;
    }
    match limit {
        Some(0) => Err("the limit must be at least 1".into()),
        Some(n) => set_path_text(&text, &["agents", "worktreeStartLimit"], &n.to_string()),
        None => Ok(text),
    }
}

/// Writes the choice, the limit and the cross-space switch that are given below `home`.
pub fn save(
    home: &Path,
    allow: Option<bool>,
    limit: Option<u32>,
    cross_space: Option<bool>,
) -> Result<(), String> {
    save_with(home, |text| set_text(text, allow, limit, cross_space))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    #[test]
    fn nothing_chosen_is_unset_with_the_default_limit() {
        for text in [
            "{}",
            r#"{"agents":{}}"#,
            r#"{"agents":{"worktreeStarts":null}}"#,
        ] {
            assert_eq!(from_text(text), WorktreeRuleSetting::default(), "{text}");
        }
        assert_eq!(WorktreeRuleSetting::default().limit, 4);
    }

    #[test]
    fn only_a_clear_allow_allows() {
        let allow = r#"{"agents":{"worktreeStarts":"allow","worktreeStartLimit":2}}"#;
        assert_eq!(
            from_text(allow),
            WorktreeRuleSetting {
                mode: WorktreeStartMode::Allow,
                limit: 2,
                cross_space: false
            }
        );
        for text in [
            r#"{"agents":{"worktreeStarts":"ask"}}"#,
            r#"{"agents":{"worktreeStarts":true}}"#,
            r#"{"agents":{"worktreeStarts":"Allow"}}"#,
            "{ half",
        ] {
            assert_eq!(from_text(text).mode, WorktreeStartMode::Ask, "{text}");
        }
    }

    #[test]
    fn a_limit_that_is_no_positive_number_is_the_default() {
        for limit in ["0", "-1", "1.5", "\"3\"", "99999999999"] {
            let text = format!(r#"{{"agents":{{"worktreeStartLimit":{limit}}}}}"#);
            assert_eq!(from_text(&text).limit, 4, "{limit}");
        }
    }

    #[test]
    fn the_choice_is_saved_alone_and_read_back() {
        let home = TestDir::new("worktree-rule");
        assert_eq!(load(&home), WorktreeRuleSetting::default());
        let path = config_path(&home);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{"theme":"dark","agents":{"keepAwake":true}}"#).unwrap();
        save(&home, Some(true), Some(7), None).unwrap();
        let saved = load(&home);
        assert_eq!((saved.mode, saved.limit), (WorktreeStartMode::Allow, 7));
        save(&home, Some(false), None, None).unwrap();
        let saved = load(&home);
        assert_eq!((saved.mode, saved.limit), (WorktreeStartMode::Ask, 7));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("\"theme\"") && text.contains("keepAwake"),
            "{text}"
        );
        assert!(save(&home, Some(true), Some(0), None).is_err());
        assert_eq!(load(&home).mode, WorktreeStartMode::Ask);
        // The limit alone leaves the choice as it is, also when nothing was chosen.
        std::fs::write(&path, "{}").unwrap();
        save(&home, None, Some(2), None).unwrap();
        let saved = load(&home);
        assert_eq!((saved.mode, saved.limit), (WorktreeStartMode::Unset, 2));
    }

    #[test]
    fn only_a_clear_allow_turns_cross_space_starts_on() {
        assert!(!from_text("{}").cross_space);
        assert!(from_text(r#"{"agents":{"crossSpaceStarts":"allow"}}"#).cross_space);
        for text in [
            r#"{"agents":{"crossSpaceStarts":"ask"}}"#,
            r#"{"agents":{"crossSpaceStarts":true}}"#,
            r#"{"agents":{"crossSpaceStarts":"ALLOW"}}"#,
            r#"{"agents":{"crossSpaceStarts":null}}"#,
            "{ half",
        ] {
            assert!(!from_text(text).cross_space, "{text}");
        }
    }

    #[test]
    fn the_cross_space_switch_is_saved_alone_and_read_back() {
        let home = TestDir::new("cross-space");
        let path = config_path(&home);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{"agents":{"worktreeStarts":"allow"}}"#).unwrap();
        save(&home, None, None, Some(true)).unwrap();
        let saved = load(&home);
        assert!(saved.cross_space);
        assert_eq!(saved.mode, WorktreeStartMode::Allow);
        save(&home, None, None, Some(false)).unwrap();
        assert!(!load(&home).cross_space);
        assert!(std::fs::read_to_string(&path).unwrap().contains("\"ask\""));
    }
}
