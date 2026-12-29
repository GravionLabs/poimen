//! Registers `poimen mcp` (the MCP server of the console binary, ADR 0012) in the MCP config of an
//! agent, next to its hooks (#614): `integration install|uninstall|status` of Claude Code
//! (`~/.claude.json`, user scope), Copilot CLI (`~/.copilot/mcp-config.json`) and Gemini CLI
//! (`~/.gemini/settings.json`, the file of its hooks) do both, and so do those of Codex CLI
//! (`~/.codex/config.toml`, the file of its hooks). opencode gets its entry in its global
//! configuration file, beside the plugin that is its hook (`mcp_config/opencode.rs`).
//!
//! The entry is `mcpServers.<poimen|poimen-rc>` (Codex CLI: the TOML table
//! `[mcp_servers.<poimen|poimen-rc>]`) with `args: ["mcp"]` and the console binary as
//! command (opencode: `mcp.servers.<poimen|poimen-rc>` with both in the array `command`). That name, the arguments and the binary's name together identify an entry as ours:
//! an entry of the same name with anything else is the user's and is never changed or removed,
//! and the other channel's entry (another name) is never touched.

use std::path::{Path, PathBuf};

use poimen_protocol::{Channel, ENV_SOCKET, ENV_TERMINAL_ID};
use serde_json::{Map, Value, json};
use toml_edit::{Array, DocumentMut, Item, RawString, Table, TableLike};

use crate::claude::{read_settings, write_atomic};
use crate::codex::{read_text, write_text};

mod opencode;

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
    /// `mcp.servers.<name>` of opencode's JSONC file.
    Opencode,
}

impl McpKind {
    /// The agent's config file below `home`; an error when it is not clear which one that is.
    pub fn file(&self, home: &Path) -> Result<PathBuf, String> {
        let default = (self.default_path)(home);
        match self.form {
            Form::Opencode => opencode::config_file(default),
            Form::Json(_) | Form::Toml => Ok(default),
        }
    }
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

/// opencode: `~/.config/opencode/opencode.json`, or `opencode.jsonc` beside it
/// ([`McpKind::file`]).
pub const OPENCODE: McpKind = McpKind {
    default_path: |home| home.join(".config").join("opencode").join("opencode.json"),
    form: Form::Opencode,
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
        Form::Opencode => {
            let text = read_text(path)?;
            let new = opencode::install(&text, exe, channel).map_err(|e| refusal(path, &e))?;
            if new == text {
                return Ok(());
            }
            write_through_link(path, &new)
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
        Form::Opencode => {
            let text = read_text(path)?;
            let Some(new) = opencode::uninstall(&text, channel).map_err(|e| refusal(path, &e))?
            else {
                return Ok(false);
            };
            write_through_link(path, &new)?;
            Ok(true)
        }
    }
}

/// Writes into the file a link points to, so that a config kept elsewhere stays linked.
fn write_through_link(path: &Path, text: &str) -> Result<(), String> {
    if path.is_symlink() {
        let target = std::fs::canonicalize(path)
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        return write_text(&target, text);
    }
    write_text(path, text)
}

/// Installed when our entry is there and its binary exists. For opencode, whose config is not the
/// file of its hooks, a config that cannot be read is no entry: the state of the hooks still shows,
/// and an install says what is wrong.
pub fn status(path: &Path, kind: McpKind, channel: Channel) -> Result<McpState, String> {
    let command = match kind.form {
        Form::Json(_) => json_command(path, channel)?,
        Form::Toml => toml_command(&read_text(path)?, channel).map_err(|e| refusal(path, &e))?,
        Form::Opencode => read_text(path)
            .and_then(|text| opencode::command(&text, channel))
            .unwrap_or_default(),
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
mod tests;
