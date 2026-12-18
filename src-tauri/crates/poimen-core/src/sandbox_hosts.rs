//! Which hosts a sandboxed agent reaches (ADR 0044): the allowlist of its profile and, in
//! `worktree`, the user's own list (`sandbox.hosts` of `config.json`).

use std::path::Path;

use serde_json::Value;

use crate::settings::{config_path, save_with, set_path_text};

/// Whether one of `patterns` covers `host`. A pattern is a host, or `*.domain` for the hosts
/// below a domain, each optionally with `:port`; without a port it covers every port.
pub fn allows(patterns: &[String], host: &str, port: u16) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    patterns.iter().any(|pattern| {
        let pattern = pattern.trim().to_ascii_lowercase();
        let (name, only) = split_port(&pattern);
        if only.is_some_and(|only| only != port) {
            return false;
        }
        match name.strip_prefix("*.") {
            Some(domain) => host
                .strip_suffix(domain)
                .is_some_and(|sub| sub.ends_with('.')),
            None => host == name,
        }
    })
}

/// `name:port` apart; an IPv6 address without brackets keeps its colons.
fn split_port(pattern: &str) -> (&str, Option<u16>) {
    if let Some(rest) = pattern.strip_prefix('[') {
        let (name, port) = rest.split_once(']').unwrap_or((rest, ""));
        return (name, port.strip_prefix(':').and_then(|p| p.parse().ok()));
    }
    match pattern.split_once(':') {
        Some((name, port)) if !port.contains(':') => (name, port.parse().ok()),
        _ => (pattern, None),
    }
}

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

    fn list(hosts: &[&str]) -> Vec<String> {
        hosts.iter().map(|h| (*h).to_owned()).collect()
    }

    #[test]
    fn a_host_is_covered_by_its_name_or_a_wildcard_of_its_domain() {
        let patterns = list(&["api.anthropic.com", "*.githubcopilot.com", "git.corp:8443"]);
        assert!(allows(&patterns, "API.anthropic.com.", 443));
        assert!(allows(&patterns, "a.githubcopilot.com", 443));
        assert!(allows(&patterns, "git.corp", 8443));
        for (host, port) in [
            ("evil.com", 443),
            ("githubcopilot.com", 443),
            ("evilgithubcopilot.com", 443),
            ("api.anthropic.com.evil.com", 443),
            ("git.corp", 443),
        ] {
            assert!(!allows(&patterns, host, port), "{host}:{port}");
        }
    }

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
