//! Registers `poimen mcp` (the MCP server of the console binary, ADR 0012) in the MCP config of an
//! agent, next to its hooks (#614): `integration install|uninstall|status` of Claude Code
//! (`~/.claude.json`, user scope), Copilot CLI (`~/.copilot/mcp-config.json`) and Gemini CLI
//! (`~/.gemini/settings.json`, the file of its hooks) do both, and so do those of Codex CLI
//! (`~/.codex/config.toml`, the file of its hooks).
//!
//! The entry is `mcpServers.<poimen|poimen-rc>` (Codex CLI: the TOML table
//! `[mcp_servers.<poimen|poimen-rc>]`) with `args: ["mcp"]` and the console binary as
//! command. That name, the arguments and the binary's name together identify an entry as ours:
//! an entry of the same name with anything else is the user's and is never changed or removed,
//! and the other channel's entry (another name) is never touched.

use std::path::{Path, PathBuf};

use poimen_protocol::{Channel, ENV_SOCKET, ENV_TERMINAL_ID};
use serde_json::{Map, Value, json};
use toml_edit::{Array, DocumentMut, Item, RawString, Table, TableLike};

use crate::claude::{read_settings, write_atomic};
use crate::codex::{read_text, write_text};

/// How an agent spells the entry and where its config lives.
#[derive(Clone, Copy)]
pub struct McpKind {
    pub default_path: fn(&Path) -> PathBuf,
    pub form: Form,
}

/// The form of the entry in the agent's config file.
#[derive(Clone, Copy)]
pub enum Form {
    /// `mcpServers.<name>` of a JSON file, as this function spells it.
    Json(fn(&Path) -> Value),
    /// The table `[mcp_servers.<name>]` of a TOML file.
    Toml,
}

/// Claude Code reads user-scope MCP servers from `~/.claude.json`.
pub const CLAUDE: McpKind = McpKind {
    default_path: |home| home.join(".claude.json"),
    form: Form::Json(
        |exe| json!({"type": "stdio", "command": exe.display().to_string(), "args": ["mcp"], "env": {}}),
    ),
};

/// Copilot CLI: `~/.copilot/mcp-config.json`, local servers list the tools they offer.
pub const COPILOT: McpKind = McpKind {
    default_path: |home| home.join(".copilot").join("mcp-config.json"),
    form: Form::Json(
        |exe| json!({"type": "local", "command": exe.display().to_string(), "args": ["mcp"], "tools": ["*"]}),
    ),
};

/// Gemini CLI: `~/.gemini/settings.json`, shared with its hooks. No `trust`: it would skip every
/// confirmation of the server's tools.
pub const GEMINI: McpKind = McpKind {
    default_path: crate::gemini::default_settings_path,
    form: Form::Json(|exe| json!({"command": exe.display().to_string(), "args": ["mcp"]})),
};

/// Codex CLI: `~/.codex/config.toml`, shared with its hooks. No approval of any tool.
pub const CODEX: McpKind = McpKind {
    default_path: crate::codex::default_config_path,
    form: Form::Toml,
};

/// The variables of a poimen terminal `poimen mcp` needs. Codex CLI starts an MCP server with a
/// few variables of its own environment only (`HOME`, `PATH`, …); the others have to be named in
/// `env_vars` (`codex-rs/rmcp-client/src/utils.rs` of Codex CLI 0.174.0).
const CODEX_ENV_VARS: [&str; 3] = [ENV_SOCKET, ENV_TERMINAL_ID, "POIMEN_STATE_DIR"];

/// What `status` found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpState {
    Installed,
    Missing,
}

/// The server's name in the config: `poimen`, on rc `poimen-rc`.
pub fn server_name(channel: Channel) -> String {
    channel.named("poimen")
}

/// File stem of the console binary: `poimen`, on rc `poimen-cli-rc` (the rc sidecar name).
pub const fn console_name(channel: Channel) -> &'static str {
    match channel {
        Channel::Stable => "poimen",
        Channel::Rc => "poimen-cli-rc",
    }
}

/// The console binary: next to `server_exe`, else on `path_var`. `None` when there is none.
pub fn console_exe(
    server_exe: &Path,
    channel: Channel,
    path_var: Option<&std::ffi::OsStr>,
) -> Option<PathBuf> {
    let file = format!("{}{}", console_name(channel), std::env::consts::EXE_SUFFIX);
    let beside = server_exe.parent().map(|d| d.join(&file));
    beside.into_iter().find(|p| p.is_file()).or_else(|| {
        std::env::split_paths(path_var?)
            .map(|d| d.join(&file))
            .find(|p| p.is_file())
    })
}

fn is_ours(entry: &Value, channel: Channel) -> bool {
    let args_ok = entry
        .get("args")
        .and_then(Value::as_array)
        .is_some_and(|a| a.len() == 1 && a[0].as_str() == Some("mcp"));
    let command = entry.get("command").and_then(Value::as_str);
    args_ok && command.is_some_and(|c| is_console(c, channel))
}

/// Whether `command` is a console binary of `channel`, wherever it lies.
fn is_console(command: &str, channel: Channel) -> bool {
    Path::new(command)
        .file_stem()
        .is_some_and(|s| s.to_str() == Some(console_name(channel)))
}

fn servers_mut(config: &mut Map<String, Value>) -> Result<&mut Map<String, Value>, String> {
    config
        .entry("mcpServers")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| "\"mcpServers\" is not an object; left untouched".to_owned())
}

/// Writes our entry into `path`, keeping everything else. Idempotent. An entry of the same name
/// that is not ours is an error and nothing is written.
pub fn install(path: &Path, kind: McpKind, exe: &Path, channel: Channel) -> Result<(), String> {
    match kind.form {
        Form::Json(entry) => json_install(path, entry(exe), channel),
        Form::Toml => {
            let text = read_text(path)?;
            let new = toml_install(&text, exe, channel).map_err(|e| refusal(path, &e))?;
            if new == text {
                return Ok(());
            }
            write_text(path, &new)
        }
    }
}

/// Removes only our entry (and the object or implicit table of the servers when that leaves it
/// empty). Returns whether anything was removed; a missing file stays missing.
pub fn uninstall(path: &Path, kind: McpKind, channel: Channel) -> Result<bool, String> {
    match kind.form {
        Form::Json(_) => json_uninstall(path, channel),
        Form::Toml => {
            let text = read_text(path)?;
            let Some(new) = toml_uninstall(&text, channel).map_err(|e| refusal(path, &e))? else {
                return Ok(false);
            };
            write_text(path, &new)?;
            Ok(true)
        }
    }
}

/// Installed when our entry is there and its binary exists.
pub fn status(path: &Path, kind: McpKind, channel: Channel) -> Result<McpState, String> {
    let command = match kind.form {
        Form::Json(_) => json_command(path, channel)?,
        Form::Toml => toml_command(&read_text(path)?, channel).map_err(|e| refusal(path, &e))?,
    };
    Ok(if command.is_some_and(|c| Path::new(&c).is_file()) {
        McpState::Installed
    } else {
        McpState::Missing
    })
}

fn json_install(path: &Path, entry: Value, channel: Channel) -> Result<(), String> {
    let mut config = read_settings(path)?;
    let name = server_name(channel);
    let servers = servers_mut(&mut config)?;
    if servers.get(&name).is_some_and(|e| !is_ours(e, channel)) {
        return Err(format!(
            "mcpServers.{name} in {} is not poimen's; left untouched",
            path.display()
        ));
    }
    servers.insert(name, entry);
    write_atomic(path, &config)
}

fn json_uninstall(path: &Path, channel: Channel) -> Result<bool, String> {
    let mut config = read_settings(path)?;
    let name = server_name(channel);
    let Some(servers) = config.get_mut("mcpServers").and_then(Value::as_object_mut) else {
        return Ok(false);
    };
    if !servers.get(&name).is_some_and(|e| is_ours(e, channel)) {
        return Ok(false);
    }
    servers.remove(&name);
    if servers.is_empty() {
        config.remove("mcpServers");
    }
    write_atomic(path, &config)?;
    Ok(true)
}

/// The command of our entry.
fn json_command(path: &Path, channel: Channel) -> Result<Option<String>, String> {
    let config = read_settings(path)?;
    Ok(config
        .get("mcpServers")
        .and_then(|s| s.get(server_name(channel)))
        .filter(|e| is_ours(e, channel))
        .and_then(|e| e.get("command").and_then(Value::as_str))
        .map(str::to_owned))
}

fn refusal(path: &Path, reason: &str) -> String {
    format!("{}: {reason}; left untouched", path.display())
}

fn parse_toml(text: &str) -> Result<DocumentMut, String> {
    text.parse::<DocumentMut>()
        .map_err(|e| format!("not valid TOML ({e})"))
}

fn toml_is_ours(entry: &Item, channel: Channel) -> bool {
    entry.as_table_like().is_some_and(|table| {
        let args_ok = table
            .get("args")
            .and_then(Item::as_array)
            .is_some_and(|a| a.len() == 1 && a.get(0).and_then(|v| v.as_str()) == Some("mcp"));
        args_ok && toml_str(table, "command").is_some_and(|c| is_console(c, channel))
    })
}

fn toml_str<'a>(table: &'a dyn TableLike, key: &str) -> Option<&'a str> {
    table.get(key).and_then(Item::as_str)
}

/// Our entry in `doc`.
fn toml_entry(doc: &DocumentMut, channel: Channel) -> Option<&dyn TableLike> {
    doc.get("mcp_servers")?
        .as_table_like()?
        .get(&server_name(channel))
        .filter(|e| toml_is_ours(e, channel))?
        .as_table_like()
}

/// Names [`CODEX_ENV_VARS`] in `env_vars` of `entry`, next to what is there. Whether it added one.
fn forward_env(entry: &mut dyn TableLike) -> bool {
    let item = entry
        .entry("env_vars")
        .or_insert_with(|| toml_edit::value(Array::new()));
    let Some(vars) = item.as_array_mut() else {
        return false;
    };
    let mut added = false;
    for name in CODEX_ENV_VARS {
        // An item is a name, or a table with a `name`.
        let named = vars.iter().any(|v| {
            let table_name = v.as_inline_table().and_then(|t| t.get("name"));
            table_name.unwrap_or(v).as_str() == Some(name)
        });
        if !named {
            vars.push(name);
            added = true;
        }
    }
    added
}

/// Sets `command` of `entry`, keeping its comment. Whether it was another one.
fn set_command(entry: &mut dyn TableLike, command: &str) -> bool {
    let Some(value) = entry.get_mut("command").and_then(Item::as_value_mut) else {
        return false;
    };
    if value.as_str() == Some(command) {
        return false;
    }
    let decor = value.decor().clone();
    *value = command.into();
    *value.decor_mut() = decor;
    true
}

/// `text` with our table. An entry of ours only gets the new `command` and the `env_vars` it
/// lacks, so that what the user added to it (timeouts, approvals of tools) stays; a complete one
/// gives `text` as it is.
fn toml_install(text: &str, exe: &Path, channel: Channel) -> Result<String, String> {
    let mut doc = parse_toml(text)?;
    let name = server_name(channel);
    let command = exe.display().to_string();
    let existing = doc
        .get_mut("mcp_servers")
        .and_then(Item::as_table_like_mut)
        .and_then(|s| s.get_mut(&name));
    if let Some(entry) = existing {
        if !toml_is_ours(entry, channel) {
            return Err(format!("mcp_servers.{name} is not poimen's"));
        }
        let Some(entry) = entry.as_table_like_mut() else {
            return Ok(text.to_owned());
        };
        let moved = set_command(entry, &command);
        let added = forward_env(entry);
        return Ok(if moved || added {
            doc.to_string()
        } else {
            text.to_owned()
        });
    }
    if !doc.contains_key("mcp_servers") {
        let mut servers = Table::new();
        servers.set_implicit(true);
        doc.insert("mcp_servers", Item::Table(servers));
    }
    let Some(servers) = doc.get_mut("mcp_servers").and_then(Item::as_table_mut) else {
        return Err("`mcp_servers` is not written as `[mcp_servers.<name>]` tables".to_owned());
    };
    let mut entry = Table::new();
    entry["command"] = toml_edit::value(command);
    entry["args"] = toml_edit::value(Array::from_iter(["mcp"]));
    forward_env(&mut entry);
    servers.insert(&name, Item::Table(entry));
    Ok(doc.to_string())
}

/// `text` without our table; `None` when there is none. A comment above its header is the
/// user's: it moves to the end of the file.
fn toml_uninstall(text: &str, channel: Channel) -> Result<Option<String>, String> {
    let mut doc = parse_toml(text)?;
    if toml_entry(&doc, channel).is_none() {
        return Ok(None);
    }
    let Some(servers) = doc.get_mut("mcp_servers").and_then(Item::as_table_like_mut) else {
        return Ok(None);
    };
    let comment = servers
        .remove(&server_name(channel))
        .as_ref()
        .and_then(Item::as_table)
        .and_then(|t| t.decor().prefix())
        .and_then(RawString::as_str)
        .filter(|prefix| prefix.contains('#'))
        .map(str::to_owned);
    if servers.is_empty()
        && doc
            .get("mcp_servers")
            .and_then(Item::as_table)
            .is_some_and(Table::is_implicit)
    {
        doc.remove("mcp_servers");
    }
    if let Some(comment) = comment {
        let trailing = doc.trailing().as_str().unwrap_or_default();
        let trailing = format!("{comment}{trailing}");
        doc.set_trailing(trailing);
    }
    Ok(Some(doc.to_string()))
}

/// The command of our entry.
fn toml_command(text: &str, channel: Channel) -> Result<Option<String>, String> {
    let doc = parse_toml(text)?;
    Ok(toml_entry(&doc, channel)
        .and_then(|e| toml_str(e, "command"))
        .map(str::to_owned))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test directory, removed when the test ends (also when it panics).
    struct Dir(crate::test_dir::TestDir);
    impl Dir {
        fn new(tag: &str) -> Self {
            Dir(crate::test_dir::TestDir::new(&format!("mcpcfg-{tag}")))
        }
        fn file(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    fn console(dir: &Dir, channel: Channel) -> PathBuf {
        let p = dir.file(&format!(
            "{}{}",
            console_name(channel),
            std::env::consts::EXE_SUFFIX
        ));
        std::fs::write(&p, "").unwrap();
        p
    }

    fn read(path: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn install_adds_the_entry_and_keeps_the_rest_of_the_file() {
        let dir = Dir::new("keep");
        let exe = console(&dir, Channel::Stable);
        let path = dir.file("claude.json");
        std::fs::write(
            &path,
            r#"{"numStartups": 7, "mcpServers": {"other": {"command": "x", "args": ["y"]}}}"#,
        )
        .unwrap();
        install(&path, CLAUDE, &exe, Channel::Stable).unwrap();
        let v = read(&path);
        assert_eq!(v["numStartups"], 7);
        assert_eq!(v["mcpServers"]["other"]["command"], "x");
        assert_eq!(v["mcpServers"]["poimen"]["args"], json!(["mcp"]));
        assert_eq!(
            v["mcpServers"]["poimen"]["command"],
            exe.display().to_string()
        );
        assert_eq!(
            status(&path, CLAUDE, Channel::Stable),
            Ok(McpState::Installed)
        );
        // Idempotent.
        install(&path, CLAUDE, &exe, Channel::Stable).unwrap();
        assert_eq!(read(&path)["mcpServers"].as_object().unwrap().len(), 2);
    }

    #[test]
    fn copilot_spells_a_local_server_with_all_tools() {
        let dir = Dir::new("copilot");
        let exe = console(&dir, Channel::Stable);
        let path = dir.file("mcp-config.json");
        install(&path, COPILOT, &exe, Channel::Stable).unwrap();
        let v = read(&path);
        assert_eq!(v["mcpServers"]["poimen"]["type"], "local");
        assert_eq!(v["mcpServers"]["poimen"]["tools"], json!(["*"]));
    }

    #[test]
    fn gemini_registers_a_stdio_server_without_trust_in_a_missing_or_empty_file() {
        let dir = Dir::new("gemini-new");
        let exe = console(&dir, Channel::Stable);
        let expected = json!({"mcpServers": {"poimen": {
            "command": exe.display().to_string(), "args": ["mcp"]
        }}});
        for (name, text) in [("missing.json", None), ("empty.json", Some(""))] {
            let path = dir.file(name);
            if let Some(text) = text {
                std::fs::write(&path, text).unwrap();
            }
            install(&path, GEMINI, &exe, Channel::Stable).unwrap();
            assert_eq!(read(&path), expected, "{name}");
        }
    }

    #[test]
    fn gemini_entry_and_hooks_share_a_file_and_leave_the_rest_alone() {
        let dir = Dir::new("gemini-shared");
        let exe = console(&dir, Channel::Stable);
        let path = dir.file("settings.json");
        let users = json!({
            "theme": "dark",
            "hooks": {"AfterTool": [{"hooks": [{"type": "command", "command": "mine"}]}]},
            "mcpServers": {"other": {"command": "x", "args": ["y"]}}
        });
        std::fs::write(&path, users.to_string()).unwrap();
        let both = || {
            crate::gemini::install(&path, &exe, Channel::Stable, None).unwrap();
            install(&path, GEMINI, &exe, Channel::Stable).unwrap();
        };
        both();
        let first = std::fs::read_to_string(&path).unwrap();
        let v = read(&path);
        assert_eq!(v["theme"], "dark");
        assert_eq!(v["mcpServers"]["other"], users["mcpServers"]["other"]);
        assert_eq!(v["mcpServers"]["poimen"]["args"], json!(["mcp"]));
        assert_eq!(v["hooks"]["AfterTool"][0], users["hooks"]["AfterTool"][0]);
        assert_eq!(v["hooks"]["AfterTool"].as_array().unwrap().len(), 2);
        both();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), first);
        assert!(crate::gemini::uninstall(&path, Channel::Stable).unwrap());
        assert!(uninstall(&path, CLAUDE, Channel::Stable).unwrap());
        assert_eq!(read(&path), users);
    }

    #[test]
    fn a_gemini_settings_file_with_comments_is_not_rewritten() {
        let dir = Dir::new("gemini-comments");
        let exe = console(&dir, Channel::Stable);
        let path = dir.file("settings.json");
        let text = "{\n  // mine\n  \"theme\": \"dark\"\n}\n";
        std::fs::write(&path, text).unwrap();
        let error = install(&path, GEMINI, &exe, Channel::Stable).unwrap_err();
        assert!(error.contains("left untouched"), "{error}");
        assert!(crate::gemini::install(&path, &exe, Channel::Stable, None).is_err());
        assert!(uninstall(&path, CLAUDE, Channel::Stable).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    }

    #[test]
    fn channels_coexist_and_each_manages_only_its_own() {
        let dir = Dir::new("channels");
        let stable = console(&dir, Channel::Stable);
        let rc = console(&dir, Channel::Rc);
        let path = dir.file("claude.json");
        install(&path, CLAUDE, &stable, Channel::Stable).unwrap();
        install(&path, CLAUDE, &rc, Channel::Rc).unwrap();
        assert_eq!(
            read(&path)["mcpServers"]["poimen-rc"]["args"],
            json!(["mcp"])
        );
        assert!(uninstall(&path, CLAUDE, Channel::Rc).unwrap());
        let v = read(&path);
        assert!(v["mcpServers"].get("poimen-rc").is_none());
        assert!(v["mcpServers"].get("poimen").is_some());
        assert_eq!(status(&path, CLAUDE, Channel::Rc), Ok(McpState::Missing));
        assert_eq!(
            status(&path, CLAUDE, Channel::Stable),
            Ok(McpState::Installed)
        );
        assert!(uninstall(&path, CLAUDE, Channel::Stable).unwrap());
        assert!(read(&path).get("mcpServers").is_none());
    }

    #[test]
    fn an_entry_of_the_users_with_our_name_is_never_touched() {
        let dir = Dir::new("foreign");
        let exe = console(&dir, Channel::Stable);
        let path = dir.file("claude.json");
        let text = r#"{"mcpServers": {"poimen": {"command": "/opt/mine", "args": ["serve"]}}}"#;
        std::fs::write(&path, text).unwrap();
        assert!(install(&path, CLAUDE, &exe, Channel::Stable).is_err());
        assert!(!uninstall(&path, CLAUDE, Channel::Stable).unwrap());
        assert_eq!(
            status(&path, CLAUDE, Channel::Stable),
            Ok(McpState::Missing)
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    }

    #[test]
    fn a_missing_file_stays_missing_and_garbage_is_left_alone() {
        let dir = Dir::new("edge");
        let path = dir.file("none.json");
        assert!(!uninstall(&path, CLAUDE, Channel::Stable).unwrap());
        assert!(!path.exists());
        assert_eq!(
            status(&path, CLAUDE, Channel::Stable),
            Ok(McpState::Missing)
        );
        let bad = dir.file("bad.json");
        std::fs::write(&bad, "[1]").unwrap();
        assert!(install(&bad, CLAUDE, &dir.file("poimen"), Channel::Stable).is_err());
        assert_eq!(std::fs::read_to_string(&bad).unwrap(), "[1]");
        let odd = dir.file("odd.json");
        std::fs::write(&odd, r#"{"mcpServers": 3}"#).unwrap();
        assert!(install(&odd, CLAUDE, &dir.file("poimen"), Channel::Stable).is_err());
    }

    #[test]
    fn an_entry_whose_binary_is_gone_is_not_installed() {
        let dir = Dir::new("gone");
        let exe = console(&dir, Channel::Stable);
        let path = dir.file("claude.json");
        install(&path, CLAUDE, &exe, Channel::Stable).unwrap();
        std::fs::remove_file(&exe).unwrap();
        assert_eq!(
            status(&path, CLAUDE, Channel::Stable),
            Ok(McpState::Missing)
        );
    }

    #[test]
    fn the_console_binary_is_found_beside_the_server_else_on_path() {
        let dir = Dir::new("find");
        let server = dir.file("poimen-server");
        assert_eq!(console_exe(&server, Channel::Stable, None), None);
        let other = Dir::new("find-path");
        let on_path = console(&other, Channel::Stable);
        let var = std::env::join_paths([&*other.0]).unwrap();
        assert_eq!(
            console_exe(&server, Channel::Stable, Some(&var)),
            Some(on_path)
        );
        let beside = console(&dir, Channel::Stable);
        assert_eq!(
            console_exe(&server, Channel::Stable, Some(&var)),
            Some(beside)
        );
        assert_eq!(console_exe(&server, Channel::Rc, None), None);
    }

    /// A config of a user's own: comments, a `notify` program, other servers and tables.
    const CODEX_USERS: &str = r#"# mine
model = "o3" # the model
notify = ["/usr/bin/poimen-server", "hook", "codex", "poimen-agent-hook"]

[mcp_servers.other]
command = "x" # keep
args = ["y"]

[profiles.fast]
model = "o4-mini"
# the end
"#;

    #[test]
    fn codex_gets_a_table_in_a_missing_or_empty_file() {
        let dir = Dir::new("codex-new");
        let exe = console(&dir, Channel::Stable);
        for (name, text) in [("missing", None), ("empty", Some(""))] {
            let path = dir.0.join(name).join("config.toml");
            if let Some(text) = text {
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, text).unwrap();
            }
            install(&path, CODEX, &exe, Channel::Stable).unwrap();
            let text = std::fs::read_to_string(&path).unwrap();
            let doc: DocumentMut = text.parse().unwrap();
            assert!(text.contains("[mcp_servers.poimen]"), "{name}: {text}");
            assert!(!text.contains("[mcp_servers]"), "{name}: {text}");
            let entry = &doc["mcp_servers"]["poimen"];
            assert_eq!(entry["command"].as_str(), exe.to_str(), "{name}");
            let args = entry["args"].as_array().unwrap().iter();
            assert_eq!(args.map(|a| a.as_str()).collect::<Vec<_>>(), [Some("mcp")]);
            assert_eq!(
                status(&path, CODEX, Channel::Stable),
                Ok(McpState::Installed)
            );
        }
    }

    #[test]
    fn codex_keeps_the_rest_of_the_file_and_uninstall_gives_it_back() {
        let exe = Path::new("/opt/poimen");
        let installed = toml_install(CODEX_USERS, exe, Channel::Stable).unwrap();
        for line in CODEX_USERS.lines() {
            assert!(installed.lines().any(|l| l == line), "{line}: {installed}");
        }
        assert!(installed.contains("[mcp_servers.poimen]\ncommand = \"/opt/poimen\""));
        // A second install changes nothing.
        assert_eq!(
            toml_install(&installed, exe, Channel::Stable).unwrap(),
            installed
        );
        assert_eq!(
            toml_uninstall(&installed, Channel::Stable).unwrap(),
            Some(CODEX_USERS.to_owned())
        );
        assert_eq!(toml_uninstall(CODEX_USERS, Channel::Stable), Ok(None));
    }

    #[test]
    fn codex_entry_of_a_moved_binary_keeps_what_the_user_added() {
        let text = r#"[mcp_servers.poimen]
command = "/old/poimen" # here
args = ["mcp"]
env_vars = ["POIMEN_SOCKET", "POIMEN_TERMINAL_ID", "POIMEN_STATE_DIR"]
tool_timeout_sec = 600

[mcp_servers.poimen.tools.report_done]
approval_mode = "approve"
"#;
        let new = toml_install(text, Path::new("/new/poimen"), Channel::Stable).unwrap();
        assert_eq!(new, text.replace("/old/poimen", "/new/poimen"));
        assert_eq!(
            toml_uninstall(&new, Channel::Stable),
            Ok(Some(String::new()))
        );
    }

    #[test]
    fn codex_entry_made_by_hand_gets_the_variables_it_lacks() {
        let exe = Path::new("/opt/poimen");
        let hand = "[mcp_servers.poimen]\ncommand = \"/opt/poimen\"\nargs = [\"mcp\"]\n";
        for (text, names) in [
            (hand.to_owned(), &CODEX_ENV_VARS[..]),
            (
                format!("{hand}env_vars = [\"MINE\", {{ name = \"POIMEN_SOCKET\" }}]\n"),
                &CODEX_ENV_VARS[1..],
            ),
        ] {
            let new = toml_install(&text, exe, Channel::Stable).unwrap();
            let doc: DocumentMut = new.parse().unwrap();
            let vars = doc["mcp_servers"]["poimen"]["env_vars"].as_array().unwrap();
            let added: Vec<_> = vars.iter().filter_map(|v| v.as_str()).collect();
            assert!(added.ends_with(names), "{new}");
            assert_eq!(new.matches("POIMEN_SOCKET").count(), 1, "{new}");
            assert_eq!(toml_install(&new, exe, Channel::Stable).unwrap(), new);
        }
    }

    #[test]
    fn codex_uninstall_keeps_a_comment_above_the_table() {
        let text = "a = 1\n\n# next: try o4\n[mcp_servers.poimen]\ncommand = \"poimen\"\nargs = [\"mcp\"]\n";
        let new = toml_uninstall(text, Channel::Stable).unwrap().unwrap();
        assert!(new.starts_with("a = 1\n"), "{new}");
        assert!(new.contains("# next: try o4"), "{new}");
        assert!(!new.contains("poimen"), "{new}");
    }

    #[test]
    fn codex_leaves_a_table_of_the_users_with_our_name() {
        let dir = Dir::new("codex-foreign");
        let exe = console(&dir, Channel::Stable);
        let path = dir.file("config.toml");
        for text in [
            "[mcp_servers.poimen]\ncommand = \"/opt/mine\"\nargs = [\"mcp\"]\n",
            "[mcp_servers.poimen]\ncommand = \"/opt/poimen\"\nargs = [\"serve\"]\n",
            "[mcp_servers.poimen]\nurl = \"https://example.com/mcp\"\n",
            "mcp_servers = 3\n",
            "mcp_servers = { other = { command = \"x\" } }\n",
        ] {
            std::fs::write(&path, text).unwrap();
            let error = install(&path, CODEX, &exe, Channel::Stable).unwrap_err();
            assert!(error.contains("left untouched"), "{error}");
            assert_eq!(
                uninstall(&path, CODEX, Channel::Stable),
                Ok(false),
                "{text}"
            );
            assert_eq!(status(&path, CODEX, Channel::Stable), Ok(McpState::Missing));
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        }
    }

    #[test]
    fn codex_config_that_cannot_be_parsed_is_refused() {
        let dir = Dir::new("codex-bad");
        let exe = console(&dir, Channel::Stable);
        let path = dir.file("config.toml");
        let text = "model = \n[oops\n";
        std::fs::write(&path, text).unwrap();
        for error in [
            install(&path, CODEX, &exe, Channel::Stable).unwrap_err(),
            uninstall(&path, CODEX, Channel::Stable).unwrap_err(),
            status(&path, CODEX, Channel::Stable).unwrap_err(),
        ] {
            assert!(error.contains("not valid TOML"), "{error}");
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    }

    #[test]
    fn codex_adds_its_table_beside_dotted_keys() {
        let text = "mcp_servers.other.command = \"x\"\n";
        let new = toml_install(text, Path::new("/opt/poimen"), Channel::Stable).unwrap();
        let doc: DocumentMut = new.parse().unwrap();
        assert_eq!(doc["mcp_servers"]["other"]["command"].as_str(), Some("x"));
        assert_eq!(
            toml_command(&new, Channel::Stable),
            Ok(Some("/opt/poimen".to_owned()))
        );
        let removed = toml_uninstall(&new, Channel::Stable).unwrap().unwrap();
        assert_eq!(removed, text);
    }

    #[test]
    fn codex_rc_table_leaves_the_stable_one_alone() {
        let stable = toml_install("", Path::new("/opt/poimen"), Channel::Stable).unwrap();
        let both = toml_install(&stable, Path::new("/opt/poimen-cli-rc"), Channel::Rc).unwrap();
        assert!(both.contains("[mcp_servers.poimen-rc]"), "{both}");
        assert!(both.contains(stable.trim()), "{both}");
        assert_eq!(toml_uninstall(&both, Channel::Rc), Ok(Some(stable)));
    }
}
