//! The user's own hosts of a sandboxed agent (ADR 0044), `sandbox.hosts` of `config.json`,
//! which the proxy of poimen's `srt` reads in `worktree` (`scripts/srt/denials.mjs`).

use std::path::Path;

use serde_json::Value;

use crate::settings::{config_path, save_with, set_path_text};

/// `host` as it goes into the user's list: a plain host name or address, never a pattern.
pub fn valid_host(host: &str) -> Result<String, String> {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let name = host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || ".-_:".contains(c));
    if host.is_empty() || host.len() > 253 || !name {
        return Err(format!("not a host name: {host:?}"));
    }
    Ok(host)
}

/// The user's own hosts of the config file under `home`; a missing or invalid file gives none.
pub fn user_hosts(home: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(config_path(home)).unwrap_or_default();
    serde_json::from_str::<Value>(&text).map_or_else(|_| Vec::new(), |root| hosts_of(&root))
}

fn hosts_of(root: &Value) -> Vec<String> {
    let list = root.pointer("/sandbox/hosts").and_then(Value::as_array);
    let strings = list.into_iter().flatten().filter_map(Value::as_str);
    strings.map(str::to_owned).collect()
}

/// Adds `host` to the user's list, keeping the rest of the file.
pub fn add_user_host(home: &Path, host: &str) -> Result<(), String> {
    let host = valid_host(host)?;
    save_with(home, |text| {
        let root: Value = serde_json::from_str(text)
            .map_err(|e| format!("config.json is not valid JSON: {e}"))?;
        let mut hosts = hosts_of(&root);
        if hosts.contains(&host) {
            return Ok(text.to_owned());
        }
        hosts.push(host.clone());
        let list = serde_json::to_string(&hosts).map_err(|e| e.to_string())?;
        set_path_text(text, &["sandbox", "hosts"], &list)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    #[test]
    fn a_pattern_is_not_a_host_of_the_user() {
        for bad in ["*", "*.com", "a b", "", "https://x.com", "x.com/y"] {
            assert!(valid_host(bad).is_err(), "{bad}");
        }
        assert_eq!(valid_host(" Git.Corp. ").unwrap(), "git.corp");
    }

    #[test]
    fn an_added_host_is_in_the_list_once_and_other_keys_stay() {
        let home = TestDir::new("poimen-sandbox-hosts-");
        assert!(user_hosts(&home).is_empty());
        std::fs::create_dir_all(config_path(&home).parent().unwrap()).unwrap();
        std::fs::write(config_path(&home), r#"{"github":{"hosts":["g"]}}"#).unwrap();
        add_user_host(&home, "git.corp").unwrap();
        add_user_host(&home, "git.corp").unwrap();
        assert_eq!(user_hosts(&home), ["git.corp"]);
        let text = std::fs::read_to_string(config_path(&home)).unwrap();
        assert!(text.contains(r#""github":{"hosts":["g"]}"#), "{text}");
    }
}
