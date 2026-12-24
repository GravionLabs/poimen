//! `terminalPriority`: the CPU and I/O priority of the terminals poimen starts. The server reads it
//! from the user config at each terminal start, so a running terminal keeps what it started with.

use serde_json::Value;

/// The resolved setting.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TerminalPriority {
    /// Terminals yield the CPU and the disk to the rest of the desktop.
    #[default]
    Low,
    Normal,
}

/// Resolves the value of the `terminalPriority` key; an invalid one warns and is the default.
pub fn resolve(value: &Value, warnings: &mut Vec<String>) -> TerminalPriority {
    match value.as_str() {
        Some("low") => TerminalPriority::Low,
        Some("normal") => TerminalPriority::Normal,
        _ => {
            warnings.push(format!(
                "terminalPriority {value} must be \"low\" or \"normal\"; using \"low\""
            ));
            TerminalPriority::Low
        }
    }
}

/// The setting of a whole config `root`; absent is the default.
pub fn from_root(root: &Value, warnings: &mut Vec<String>) -> TerminalPriority {
    match root.get("terminalPriority") {
        None | Some(Value::Null) => TerminalPriority::default(),
        Some(value) => resolve(value, warnings),
    }
}

/// The setting from the config `text`; a text that does not parse is the default.
pub fn from_text(text: &str) -> TerminalPriority {
    crate::jsonc::from_str::<Value>(text).map_or_else(
        |_| TerminalPriority::default(),
        |root| from_root(&root, &mut Vec::new()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(json: &str) -> (TerminalPriority, Vec<String>) {
        let mut warnings = Vec::new();
        let root: Value = serde_json::from_str(json).unwrap();
        (from_root(&root, &mut warnings), warnings)
    }

    #[test]
    fn reads_both_values_and_is_low_without_one() {
        for (json, want) in [
            ("{}", TerminalPriority::Low),
            (r#"{"terminalPriority":null}"#, TerminalPriority::Low),
            (r#"{"terminalPriority":"low"}"#, TerminalPriority::Low),
            (r#"{"terminalPriority":"normal"}"#, TerminalPriority::Normal),
        ] {
            assert_eq!(read(json), (want, Vec::new()), "{json}");
        }
    }

    #[test]
    fn an_invalid_value_warns_and_stays_low() {
        for json in [
            r#"{"terminalPriority":"high"}"#,
            r#"{"terminalPriority":3}"#,
        ] {
            let (priority, warnings) = read(json);
            assert_eq!(priority, TerminalPriority::Low, "{json}");
            assert_eq!(warnings.len(), 1, "{warnings:?}");
        }
        assert_eq!(from_text("not json"), TerminalPriority::Low);
    }
}
