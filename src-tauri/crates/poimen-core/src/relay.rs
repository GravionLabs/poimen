//! `relay` in the user config (ADR 0037): the relay through which `poimen-server` reaches paired
//! phones. Absent `relay.url` is off: the server opens no outward connection.
//!
//! ```json
//! "relay": { "url": "wss://relay.example.org", "tokenFile": "~/.config/poimen/relay-token" }
//! ```
//!
//! `tokenFile` names a file that only its owner may read (mode 0600) with the relay's access
//! token; the token itself is never in the config, which is exported and shared.

use std::fmt;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// The resolved `relay` setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relay {
    /// `wss://`, or `ws://` to a loopback address only.
    pub url: String,
    /// Absolute, `~/` expanded.
    pub token_file: PathBuf,
}

/// The access token read from `tokenFile`. Its `Debug` never shows it.
#[derive(Clone, PartialEq, Eq)]
pub struct Token(String);

impl Token {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token(<redacted>)")
    }
}

/// The setting of a whole config `root`; `None` when `relay.url` is absent or invalid. An invalid
/// field warns and turns the relay off.
pub fn from_root(root: &Value, home: &Path, warnings: &mut Vec<String>) -> Option<Relay> {
    let value = root.get("relay").filter(|v| !v.is_null())?;
    let Some(object) = value.as_object() else {
        warnings.push("relay must be an object".into());
        return None;
    };
    let url = match object.get("url") {
        None | Some(Value::Null) => return None,
        Some(Value::String(url)) if valid_url(url.trim()) => url.trim().to_string(),
        Some(_) => {
            warnings.push(
                "relay.url must be a wss:// URL (ws:// only to a loopback address); the relay is off"
                    .into(),
            );
            return None;
        }
    };
    let token_file = match object.get("tokenFile") {
        Some(Value::String(path)) => expand(path.trim(), home),
        _ => None,
    };
    let Some(token_file) = token_file else {
        warnings.push(
            "relay.tokenFile must be the absolute or ~/ path of the access token file; the relay is off"
                .into(),
        );
        return None;
    };
    Some(Relay { url, token_file })
}

/// Reads the access token: the file's text without surrounding whitespace. Refused when the file
/// is empty or, on Unix, readable by others than its owner.
pub fn read_token(path: &Path) -> Result<Token, String> {
    let shown = path.display();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let meta = std::fs::metadata(path).map_err(|e| format!("{shown}: {e}"))?;
        let mode = meta.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return Err(format!(
                "{shown} has mode {mode:o}; it must be readable by its owner only (chmod 600)"
            ));
        }
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("{shown}: {e}"))?;
    let token = text.trim();
    if token.is_empty() {
        return Err(format!("{shown} is empty"));
    }
    Ok(Token(token.to_string()))
}

fn expand(path: &str, home: &Path) -> Option<PathBuf> {
    let path = match path.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(path),
    };
    path.is_absolute().then_some(path)
}

/// `wss://host[:port][/path]` without a query, or `ws://` to `localhost`, `127.0.0.1` or `[::1]`: the access
/// token is sent in the first message, so it never crosses a network in the clear.
fn valid_url(url: &str) -> bool {
    // The server appends the relay's paths, so a query or a fragment has no place.
    if url
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || c == '?' || c == '#')
    {
        return false;
    }
    let (secure, rest) = if let Some(rest) = url.strip_prefix("wss://") {
        (true, rest)
    } else if let Some(rest) = url.strip_prefix("ws://") {
        (false, rest)
    } else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host = match authority.strip_prefix('[') {
        Some(v6) => match v6.split_once(']') {
            Some((host, _)) => host,
            None => return false,
        },
        None => authority.split(':').next().unwrap_or_default(),
    };
    !host.is_empty() && (secure || matches!(host, "localhost" | "127.0.0.1" | "::1"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use crate::test_dir::TestDir;
    use serde_json::json;

    // `Path::is_absolute` needs a drive or UNC prefix on Windows, so the
    // fixtures use a root that is absolute on the platform under test.
    #[cfg(unix)]
    const HOME: &str = "/home/u";
    #[cfg(windows)]
    const HOME: &str = r"C:\Users\u";
    #[cfg(unix)]
    const TOKEN: &str = "/t";
    #[cfg(windows)]
    const TOKEN: &str = r"C:\t";

    fn resolve(root: Value) -> (Option<Relay>, Vec<String>) {
        let mut warnings = Vec::new();
        let relay = from_root(&root, Path::new(HOME), &mut warnings);
        (relay, warnings)
    }

    #[test]
    fn absent_url_is_off_without_a_warning() {
        assert_eq!(resolve(json!({})), (None, vec![]));
        assert_eq!(resolve(json!({ "relay": null })), (None, vec![]));
        assert_eq!(
            resolve(json!({ "relay": { "tokenFile": TOKEN } })),
            (None, vec![])
        );
    }

    #[test]
    fn url_and_token_file_resolve_with_the_home_expanded() {
        let (relay, warnings) = resolve(json!({
            "relay": { "url": " wss://relay.example.org/poimen ", "tokenFile": "~/.config/poimen/relay-token" }
        }));
        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(
            relay,
            Some(Relay {
                url: "wss://relay.example.org/poimen".into(),
                token_file: Path::new(HOME).join(".config/poimen/relay-token"),
            })
        );
    }

    #[test]
    fn plain_ws_is_allowed_to_loopback_only() {
        for url in ["ws://127.0.0.1:8080", "ws://localhost", "ws://[::1]:9/x"] {
            let (relay, _) = resolve(json!({ "relay": { "url": url, "tokenFile": TOKEN } }));
            assert!(relay.is_some(), "{url}");
        }
        for url in [
            "ws://relay.example.org",
            "ws://10.0.0.1:80",
            "https://relay.example.org",
            "wss://",
            "wss://user@relay.example.org",
            "wss://relay example",
            "wss://relay.example.org/p?a=1",
        ] {
            let (relay, warnings) = resolve(json!({ "relay": { "url": url, "tokenFile": TOKEN } }));
            assert_eq!(relay, None, "{url}");
            assert_eq!(warnings.len(), 1, "{url}");
        }
    }

    #[test]
    fn a_missing_or_relative_token_file_turns_the_relay_off() {
        for relay in [
            json!({ "url": "wss://r.example" }),
            json!({ "url": "wss://r.example", "tokenFile": "relay-token" }),
            json!({ "url": "wss://r.example", "tokenFile": 7 }),
        ] {
            let (resolved, warnings) = resolve(json!({ "relay": relay }));
            assert_eq!(resolved, None);
            assert!(warnings[0].contains("relay.tokenFile"), "{warnings:?}");
        }
        let (resolved, warnings) = resolve(json!({ "relay": "wss://r.example" }));
        assert_eq!(resolved, None);
        assert_eq!(warnings, vec!["relay must be an object".to_string()]);
    }

    #[cfg(unix)]
    fn write_mode(path: &Path, text: &str, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(path, text).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn the_token_is_read_from_an_owner_only_file() {
        let dir = TestDir::new("poimen-relay-token-");
        let path = dir.join("relay-token");
        write_mode(&path, "  secret-token\n", 0o600);
        assert_eq!(read_token(&path).unwrap().as_str(), "secret-token");
        assert_eq!(
            format!("{:?}", read_token(&path).unwrap()),
            "Token(<redacted>)"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_token_file_others_may_read_or_an_empty_one_is_refused() {
        let dir = TestDir::new("poimen-relay-token-");
        let path = dir.join("relay-token");
        write_mode(&path, "secret-token", 0o644);
        let error = read_token(&path).unwrap_err();
        assert!(error.contains("mode 644"), "{error}");
        assert!(!error.contains("secret-token"), "{error}");
        write_mode(&path, " \n", 0o600);
        assert!(read_token(&path).unwrap_err().contains("is empty"));
        assert!(read_token(&dir.join("missing")).is_err());
    }
}
