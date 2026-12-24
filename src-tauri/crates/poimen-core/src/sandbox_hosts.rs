//! The user's own hosts of a sandboxed agent (ADR 0044), `sandbox.hosts` of `config.json`,
//! which the proxy of poimen's `srt` reads in `worktree` (`scripts/srt/denials.mjs`).

use std::path::Path;

use serde_json::Value;

use crate::settings::{save_with, set_path_text};

/// One entry of `sandbox.hosts` in the form it is stored and matched: a host name or `*.domain`,
/// each optionally with `:port`. A name has two labels or more (`srt` refuses its whole settings
/// over a dotless one) and is neither an IP address nor under `localhost`.
///
/// The only reader of the rules in Rust. `hostEntry` in `scripts/srt/denials.mjs` repeats them;
/// `checkHost` in `src/app/core/sandbox-hosts.ts` does too; `scripts/srt/host-entries.json` is the
/// table of all three.
pub fn valid_host(entry: &str) -> Result<String, String> {
    canonical(entry).ok_or_else(|| format!("not a host name: {entry:?}"))
}

fn canonical(entry: &str) -> Option<String> {
    let entry = entry.trim().to_ascii_lowercase();
    let (host, port) = match entry.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (entry.as_str(), None),
    };
    if let Some(port) = port {
        let digits = port.bytes().all(|b| b.is_ascii_digit()) && !port.starts_with('0');
        if !digits || port.parse::<u16>().is_err() {
            return None;
        }
    }
    let host = host.strip_suffix('.').unwrap_or(host);
    let name = host.strip_prefix("*.").unwrap_or(host);
    let label = |l: &str| {
        (1..=63).contains(&l.len())
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    let last = name.rsplit('.').next()?;
    // A last label that is a number makes the whole an IPv4 address to a resolver.
    let number = last.bytes().all(|b| b.is_ascii_digit())
        || last
            .strip_prefix("0x")
            .is_some_and(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit()));
    let valid = name.len() <= 253
        && name.contains('.')
        && name.split('.').all(label)
        && !number
        && last != "localhost";
    valid.then(|| match port {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    })
}

/// Adds `host` to the user's list, keeping the rest of the file and of the list.
pub fn add_user_host(home: &Path, host: &str) -> Result<(), String> {
    let host = valid_host(host)?;
    save_with(home, |text| {
        let root: Value = crate::jsonc::from_str(text)
            .map_err(|e| format!("config.json is not valid JSON: {e}"))?;
        let list = root.pointer("/sandbox/hosts").and_then(Value::as_array);
        let mut hosts = list.cloned().unwrap_or_default();
        let same = |v: &Value| v.as_str().and_then(canonical).as_ref() == Some(&host);
        if hosts.iter().any(same) {
            return Ok(text.to_owned());
        }
        hosts.push(Value::from(host.as_str()));
        let list = serde_json::to_string(&hosts).map_err(|e| e.to_string())?;
        set_path_text(text, &["sandbox", "hosts"], &list)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox_profile::settings_of_home;
    use crate::settings::config_path;
    use crate::test_dir::TestDir;

    #[derive(serde::Deserialize)]
    struct Table {
        valid: Vec<(String, String)>,
        invalid: Vec<String>,
    }

    #[test]
    fn the_shared_table_of_entries() {
        let text = include_str!("../../../../scripts/srt/host-entries.json");
        let table: Table = serde_json::from_str(text).unwrap();
        for (entry, canonical) in table.valid {
            assert_eq!(valid_host(&entry), Ok(canonical), "{entry}");
        }
        for entry in table.invalid {
            assert!(valid_host(&entry).is_err(), "{entry}");
        }
    }

    #[test]
    fn an_added_host_is_read_by_the_settings_once_and_the_rest_stays() {
        let home = TestDir::new("poimen-sandbox-hosts-");
        std::fs::create_dir_all(config_path(&home).parent().unwrap()).unwrap();
        let config = r#"{"github":{"hosts":["g"]},"sandbox":{"hosts":["nodot"]}}"#;
        std::fs::write(config_path(&home), config).unwrap();
        add_user_host(&home, "Git.Corp.example.").unwrap();
        add_user_host(&home, "git.corp.example").unwrap();
        add_user_host(&home, "git.corp.example:8443").unwrap();
        let read = settings_of_home(Some(&home)).hosts;
        assert_eq!(read, ["git.corp.example", "git.corp.example:8443"]);
        let text = std::fs::read_to_string(config_path(&home)).unwrap();
        assert!(text.contains(r#""github":{"hosts":["g"]}"#), "{text}");
        assert!(
            text.contains(r#"["nodot","git.corp.example","git.corp.example:8443"]"#),
            "{text}"
        );
    }
}
