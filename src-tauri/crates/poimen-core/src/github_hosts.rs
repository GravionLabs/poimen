//! The GitHub hosts poimen recognizes in remotes: `github.com` and the GitHub Enterprise Server
//! hosts of `github.hosts` in `config.json`.

use std::sync::RwLock;

use serde_json::Value;

/// The default host.
pub const GITHUB_COM: &str = "github.com";

/// The configured hosts; `None` until the first use or [`set`], then read from `config.json`.
static HOSTS: RwLock<Option<Vec<String>>> = RwLock::new(None);

/// Lowercase host name of a `github.hosts` entry: a bare name, without scheme, user, port or path.
fn normalize(entry: &str) -> Option<String> {
    let host = entry.trim().to_ascii_lowercase();
    let ok = !host.is_empty()
        && !host.starts_with(['.', '-'])
        && !host.ends_with(['.', '-'])
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'));
    ok.then_some(host)
}

/// The `github.hosts` list of a `github` object: invalid entries warn and are skipped, duplicates
/// and `github.com` itself are dropped.
pub fn parse(value: &Value, warnings: &mut Vec<String>) -> Vec<String> {
    let Some(entries) = value.as_array() else {
        warnings.push("github.hosts must be a list of host names".into());
        return Vec::new();
    };
    let mut hosts: Vec<String> = Vec::new();
    for entry in entries {
        match entry.as_str().and_then(normalize) {
            Some(h) if h == GITHUB_COM || hosts.contains(&h) => {}
            Some(h) => hosts.push(h),
            None => warnings.push(format!(
                "github.hosts: {entry} is not a host name (like ghe.example.com); skipped"
            )),
        }
    }
    hosts
}

/// The `github.hosts` of the config text; empty when absent or unreadable.
pub fn from_config_text(text: &str) -> Vec<String> {
    crate::jsonc::from_str::<Value>(text)
        .ok()
        .and_then(|root| root.get("github")?.get("hosts").cloned())
        .map(|v| parse(&v, &mut Vec::new()))
        .unwrap_or_default()
}

/// Replaces the configured hosts of this process (the settings loader calls it on every load).
pub fn set(hosts: Vec<String>) {
    *HOSTS.write().unwrap_or_else(|e| e.into_inner()) = Some(hosts);
}

/// The configured hosts, without `github.com`. A process that never called [`set`] reads
/// `config.json` once.
pub fn configured() -> Vec<String> {
    if let Some(hosts) = HOSTS.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return hosts.clone();
    }
    let hosts = std::env::home_dir()
        .and_then(|home| std::fs::read_to_string(crate::settings::config_path(&home)).ok())
        .map(|text| from_config_text(&text))
        .unwrap_or_default();
    set(hosts.clone());
    hosts
}

/// Whether `host` (any case) is `github.com`, `ssh.github.com` or one of `hosts`.
pub fn is_github(host: &str, hosts: &[String]) -> bool {
    host.eq_ignore_ascii_case(GITHUB_COM)
        || host.eq_ignore_ascii_case("ssh.github.com")
        || hosts.iter().any(|h| h.eq_ignore_ascii_case(host))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hosts(json: &str) -> (Vec<String>, Vec<String>) {
        let mut w = Vec::new();
        let h = parse(&serde_json::from_str(json).unwrap(), &mut w);
        (h, w)
    }

    #[test]
    fn hosts_are_lowercased_deduplicated_and_github_com_is_dropped() {
        let (h, w) = hosts(r#"["GHE.Example.com", "ghe.example.com", "github.com", "git.corp"]"#);
        assert_eq!(h, ["ghe.example.com", "git.corp"]);
        assert!(w.is_empty());
    }

    #[test]
    fn invalid_entries_warn_and_are_skipped() {
        let (h, w) = hosts(r#"["https://ghe.example.com", "", 3, "a b", "ok.example"]"#);
        assert_eq!(h, ["ok.example"]);
        assert_eq!(w.len(), 4);
        let (h, w) = hosts(r#""ghe.example.com""#);
        assert!(h.is_empty());
        assert_eq!(w, ["github.hosts must be a list of host names"]);
    }

    #[test]
    fn the_config_text_gives_its_hosts_or_none() {
        assert_eq!(
            from_config_text(r#"{"github":{"hosts":["ghe.example.com"]}}"#),
            ["ghe.example.com"]
        );
        assert!(from_config_text("{}").is_empty());
        assert!(from_config_text("not json").is_empty());
    }

    #[test]
    fn is_github_knows_the_default_and_the_configured_hosts() {
        let h = vec!["ghe.example.com".to_owned()];
        assert!(is_github("GitHub.com", &h));
        assert!(is_github("GHE.example.com", &h));
        assert!(!is_github("ghe.example.com", &[]));
        assert!(!is_github("gitlab.com", &h));
    }
}
