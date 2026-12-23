//! Accounts per agent provider (`accounts` in `config.json`, ADR 0031, #1351): a named
//! configuration directory of an agent CLI. An agent started with an account gets the directory in
//! the variable of its harness (`accountEnv`, `CLAUDE_CONFIG_DIR` for Claude Code) and nothing
//! else; poimen stores the name and the directory, never a token. The app reads the setting for
//! its dialogs and the import check, the server to start and resume an agent with an account.
//!
//! ```json
//! "accounts": { "claude": [{ "name": "work", "dir": "~/.claude-work" }] }
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::harness::{self, Harness};

/// Longest account name, in characters.
pub const MAX_NAME: usize = 64;

/// One account: the harness it is for, its name and its configuration directory as written (a
/// leading `~` is the home directory).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Account {
    pub agent: String,
    pub name: String,
    pub dir: String,
}

fn parse_one(agent: &str, value: &Value) -> Result<Account, String> {
    let obj = value.as_object().ok_or("must be an object")?;
    if let Some(key) = obj.keys().find(|k| *k != "name" && *k != "dir") {
        return Err(format!(
            "{key} is not allowed: an account is a name and a dir only"
        ));
    }
    let name = match obj.get("name") {
        Some(Value::String(n)) if !n.trim().is_empty() && n.trim().chars().count() <= MAX_NAME => {
            n.trim().to_owned()
        }
        _ => {
            return Err(format!(
                "name must be a string of 1 to {MAX_NAME} characters"
            ));
        }
    };
    let dir = match obj.get("dir") {
        Some(Value::String(d))
            if is_home_relative(d.trim()) || Path::new(d.trim()).is_absolute() =>
        {
            d.trim().to_owned()
        }
        _ => return Err("dir must be an absolute path or start with ~".into()),
    };
    Ok(Account {
        agent: agent.to_owned(),
        name,
        dir,
    })
}

fn is_home_relative(dir: &str) -> bool {
    dir == "~" || dir.starts_with("~/") || dir.starts_with("~\\")
}

/// Resolves the value of the `accounts` key: an object of harness id to a list of accounts.
/// Invalid entries and a second account of the same name for one harness warn and are skipped.
pub fn resolve(value: &Value, warnings: &mut Vec<String>) -> Vec<Account> {
    let Some(map) = value.as_object() else {
        warnings.push("accounts must be an object of agent to a list of accounts".into());
        return Vec::new();
    };
    let mut out: Vec<Account> = Vec::new();
    for (agent, list) in map {
        let Some(items) = list.as_array() else {
            warnings.push(format!("accounts.{agent} must be an array; ignored"));
            continue;
        };
        for (i, item) in items.iter().enumerate() {
            match parse_one(agent, item) {
                Ok(a) if out.iter().any(|o| o.agent == a.agent && o.name == a.name) => warnings
                    .push(format!(
                        "accounts.{agent}[{i}]: a second account {}; ignored",
                        a.name
                    )),
                Ok(a) => out.push(a),
                Err(e) => warnings.push(format!("accounts.{agent}[{i}]: {e}; ignored")),
            }
        }
    }
    out
}

/// The accounts of a whole config `root`; none when the key is absent.
pub fn from_root(root: &Value, warnings: &mut Vec<String>) -> Vec<Account> {
    root.get("accounts")
        .map_or_else(Vec::new, |v| resolve(v, warnings))
}

/// The directory of `account` as a path: a leading `~` is `home`.
pub fn dir_path(account: &Account, home: &Path) -> PathBuf {
    let dir = account.dir.as_str();
    match dir.strip_prefix('~') {
        Some("") => home.to_path_buf(),
        Some(rest) if is_home_relative(dir) => home.join(&rest[1..]),
        _ => PathBuf::from(dir),
    }
}

/// The environment that starts the harness `agent` with the account `name` of the config `root`:
/// the harness's `accountEnv` set to the account's directory. An error names what is missing (an
/// unknown harness, one without `accountEnv`, an account that is not in the settings).
pub fn env_for(
    root: &Value,
    home: &Path,
    agent: &str,
    name: &str,
) -> Result<BTreeMap<String, String>, String> {
    let harnesses = match root.get("harnesses") {
        Some(v) => harness::resolve(v, &mut Vec::new()),
        None => harness::default_harnesses(),
    };
    let h = harnesses
        .iter()
        .find(|h| h.id == agent)
        .ok_or_else(|| format!("there is no harness {agent}"))?;
    let accounts = from_root(root, &mut Vec::new());
    let account = accounts
        .iter()
        .find(|a| a.agent == agent && a.name == name)
        .ok_or_else(|| format!("there is no {agent} account {name} in the settings"))?;
    env_of(h, &dir_path(account, home))
        .ok_or_else(|| format!("the harness {agent} cannot start with an account"))
}

/// `accountEnv` of `h` set to `dir`; `None` when the harness has no such variable.
pub fn env_of(h: &Harness, dir: &Path) -> Option<BTreeMap<String, String>> {
    let var = h.account_env.as_deref()?;
    Some(BTreeMap::from([(
        var.to_owned(),
        dir.display().to_string(),
    )]))
}

/// The account entries of `agent` in the config `text` as written (invalid ones too, so a write
/// keeps them).
fn entries_of(text: &str, agent: &str) -> Result<Vec<Value>, String> {
    let root: Value = if text.trim().is_empty() {
        Value::Object(Default::default())
    } else {
        crate::jsonc::from_str(text).map_err(|e| format!("config.json is not valid JSON: {e}"))?
    };
    match root.get("accounts").map(|a| a.get(agent)) {
        None | Some(None) => Ok(Vec::new()),
        Some(Some(Value::Array(items))) => Ok(items.clone()),
        Some(Some(_)) => Err(format!("accounts.{agent} is not an array; left untouched")),
    }
}

/// Checks a new account against the config `root`: the harness takes an account, the name and the
/// directory are valid and the name is not taken. Answers the entry as it will be written.
pub fn check_new(root: &Value, agent: &str, name: &str, dir: &str) -> Result<Account, String> {
    let harnesses = match root.get("harnesses") {
        Some(v) => harness::resolve(v, &mut Vec::new()),
        None => harness::default_harnesses(),
    };
    let h = harnesses
        .iter()
        .find(|h| h.id == agent)
        .ok_or_else(|| format!("there is no harness {agent}"))?;
    if h.account_env.is_none() {
        return Err(format!("the harness {agent} cannot start with an account"));
    }
    let account = parse_one(agent, &serde_json::json!({ "name": name, "dir": dir }))?;
    if from_root(root, &mut Vec::new())
        .iter()
        .any(|a| a.agent == agent && a.name == account.name)
    {
        return Err(format!(
            "there is a {agent} account {} already",
            account.name
        ));
    }
    Ok(account)
}

/// The config `text` with `account` appended to `accounts.<agent>`; other keys, other agents and
/// the other entries stay as they are.
pub fn add_text(text: &str, account: &Account) -> Result<String, String> {
    let mut items = entries_of(text, &account.agent)?;
    items.push(serde_json::json!({ "name": account.name, "dir": account.dir }));
    let value = serde_json::to_string(&items).map_err(|e| e.to_string())?;
    crate::settings::set_path_text(text, &["accounts", &account.agent], &value)
}

/// The config `text` without the account `name` of `agent`; an error when there is none.
pub fn remove_text(text: &str, agent: &str, name: &str) -> Result<String, String> {
    let items = entries_of(text, agent)?;
    let before = items.len();
    let kept: Vec<Value> = items
        .into_iter()
        .filter(|v| v.get("name").and_then(Value::as_str).map(str::trim) != Some(name))
        .collect();
    if kept.len() == before {
        return Err(format!(
            "there is no {agent} account {name} in the settings"
        ));
    }
    let value = serde_json::to_string(&kept).map_err(|e| e.to_string())?;
    crate::settings::set_path_text(text, &["accounts", agent], &value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// An absolute path on this platform (`/w` is not one on Windows).
    fn abs(p: &str) -> String {
        if cfg!(windows) {
            format!("C:{}", p.replace('/', "\\"))
        } else {
            p.to_owned()
        }
    }

    fn resolved(v: Value) -> (Vec<Account>, Vec<String>) {
        let mut w = Vec::new();
        let a = resolve(&v, &mut w);
        (a, w)
    }

    #[test]
    fn parses_named_directories_per_agent() {
        let (a, w) = resolved(json!({"claude": [
            {"name": " work ", "dir": "~/.claude-work"},
            {"name": "home", "dir": abs("/opt/claude home")}
        ]}));
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(
            a,
            [
                Account {
                    agent: "claude".into(),
                    name: "work".into(),
                    dir: "~/.claude-work".into()
                },
                Account {
                    agent: "claude".into(),
                    name: "home".into(),
                    dir: abs("/opt/claude home")
                }
            ]
        );
        assert_eq!(
            serde_json::to_value(&a[0]).unwrap(),
            json!({"agent": "claude", "name": "work", "dir": "~/.claude-work"})
        );
    }

    #[test]
    fn an_entry_with_anything_but_a_name_and_a_dir_is_refused() {
        let (a, w) = resolved(json!({"claude": [
            {"name": "work", "dir": abs("/w"), "token": "sk-1"},
            {"name": "", "dir": abs("/w")},
            {"name": "rel", "dir": "relative/dir"},
            {"name": "x".repeat(MAX_NAME + 1), "dir": abs("/w")},
            {"name": "ok", "dir": abs("/w")},
            {"name": "ok", "dir": abs("/v")},
            5
        ], "copilot": "x"}));
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].dir, abs("/w"));
        assert_eq!(w.len(), 7, "{w:?}");
        assert!(w[0].contains("token is not allowed"), "{w:?}");
        assert!(
            !w.iter().any(|m| m.contains("sk-1")),
            "a value is never echoed"
        );
        let (a, w) = resolved(json!([]));
        assert!(a.is_empty());
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn the_directory_expands_a_leading_tilde() {
        let home = Path::new("/home/u");
        let at = |dir: &str| {
            dir_path(
                &Account {
                    agent: "claude".into(),
                    name: "n".into(),
                    dir: dir.into(),
                },
                home,
            )
        };
        assert_eq!(at("~/.claude-work"), home.join(".claude-work"));
        assert_eq!(at("~"), home);
        assert_eq!(at("/abs/dir"), PathBuf::from("/abs/dir"));
    }

    #[test]
    fn env_for_points_the_harness_variable_at_the_account_directory() {
        let root = json!({"accounts": {"claude": [{"name": "work", "dir": "~/cw"}]}});
        let home = Path::new("/home/u");
        let env = env_for(&root, home, "claude", "work").unwrap();
        assert_eq!(
            env,
            BTreeMap::from([(
                "CLAUDE_CONFIG_DIR".to_owned(),
                home.join("cw").display().to_string()
            )])
        );
        assert!(
            env_for(&root, home, "claude", "other")
                .unwrap_err()
                .contains("no claude account")
        );
        assert!(
            env_for(&root, home, "nope", "work")
                .unwrap_err()
                .contains("no harness")
        );
        let copilot = json!({"accounts": {"copilot": [{"name": "work", "dir": abs("/c")}]}});
        assert!(
            env_for(&copilot, home, "copilot", "work")
                .unwrap_err()
                .contains("cannot start with an account")
        );
    }

    #[test]
    fn a_new_account_needs_a_harness_with_account_env_and_a_free_name() {
        let root = json!({"accounts": {"claude": [{"name": "work", "dir": "~/cw"}]}});
        let ok = check_new(&root, "claude", " home ", "~/.claude-home").unwrap();
        assert_eq!(
            (ok.name.as_str(), ok.dir.as_str()),
            ("home", "~/.claude-home")
        );
        let err = |agent, name, dir| check_new(&root, agent, name, dir).unwrap_err();
        assert!(err("claude", "work", "~/x").contains("already"));
        assert!(err("copilot", "a", "~/x").contains("cannot start with an account"));
        assert!(err("nope", "a", "~/x").contains("no harness"));
        assert!(err("claude", "", "~/x").contains("name"));
        assert!(err("claude", "a", "rel/dir").contains("dir"));
    }

    #[test]
    fn add_and_remove_write_only_the_accounts_of_the_agent() {
        let text = r#"{"theme": "dark", "accounts": {"claude": [{"name": "work", "dir": "~/cw"}], "x": [1]}}"#;
        let account = Account {
            agent: "claude".into(),
            name: "home".into(),
            dir: "~/ch".into(),
        };
        let added = add_text(text, &account).unwrap();
        let root: Value = serde_json::from_str(&added).unwrap();
        assert_eq!(root["theme"], "dark");
        assert_eq!(root["accounts"]["x"], json!([1]));
        assert_eq!(
            root["accounts"]["claude"],
            json!([{"name": "work", "dir": "~/cw"}, {"name": "home", "dir": "~/ch"}])
        );
        let removed = remove_text(&added, "claude", "work").unwrap();
        let root: Value = serde_json::from_str(&removed).unwrap();
        assert_eq!(
            root["accounts"]["claude"],
            json!([{"name": "home", "dir": "~/ch"}])
        );
        assert!(remove_text(&removed, "claude", "work").is_err());
        let first = add_text("{}", &account).unwrap();
        let root: Value = serde_json::from_str(&first).unwrap();
        assert_eq!(
            root["accounts"]["claude"],
            json!([{"name": "home", "dir": "~/ch"}])
        );
    }
}
