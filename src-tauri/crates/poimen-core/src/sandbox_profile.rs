//! Sandbox profiles (ADR 0044): their names, the user's settings (`sandbox` in `config.json`) and
//! which profile a start gets.

use crate::sandbox_hosts::valid_host;

/// What an agent process may do, ordered from the loosest to the strictest.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Profile {
    /// As the user: nothing is wrapped.
    #[default]
    None,
    /// Writes in its worktree, temp, its account and the package caches.
    Worktree,
    /// As `Worktree`; the network reaches the harness API only.
    Offline,
}

impl Profile {
    /// The profile named `name` in a config; `None` for an unknown name.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "none" => Some(Profile::None),
            "worktree" => Some(Profile::Worktree),
            "offline" => Some(Profile::Offline),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Profile::None => "none",
            Profile::Worktree => "worktree",
            Profile::Offline => "offline",
        }
    }
}

/// The profile of a start: `own` is the user's choice (their task mode or script) and replaces
/// the `default` of the settings; `repo` is what a repository asks for (project file, its
/// scripts) and only tightens.
pub fn resolve(default: Profile, own: Option<Profile>, repo: Option<Profile>) -> Profile {
    own.unwrap_or(default).max(repo.unwrap_or_default())
}

/// `sandbox` in `config.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct Settings {
    pub profile: Profile,
    /// The user's own hosts, reached in `worktree`.
    pub hosts: Vec<String>,
    /// The secrets a sandboxed agent gets (`sandbox.secrets`); the user's `config.json` is the
    /// only place that names them.
    #[serde(skip)]
    pub secrets: Vec<Secret>,
}

/// One entry of `sandbox.secrets`: where the value is, which hosts it is for and the variable
/// the agent's tools read it from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Secret {
    /// `op://vault/item/field` or `op://vault/item/section/field`.
    pub reference: String,
    /// Host names or `*.domain`, without a port; the proxy terminates TLS for these only.
    pub hosts: Vec<String>,
    pub env: String,
}

/// Why a project file or an agent script cannot name secrets.
pub const SECRETS_USER_ONLY: &str =
    "secrets are named in the user's config.json only, not in a repository";

/// `sandbox.secrets[i]`, or why it is refused (the message names the field).
fn secret(at: &str, value: &serde_json::Value, taken: &[Secret]) -> Result<Secret, String> {
    let map = value
        .as_object()
        .ok_or_else(|| format!("{at} must be an object"))?;
    let text = |key: &str| map.get(key).and_then(serde_json::Value::as_str);
    let reference = text("reference")
        .filter(|r| valid_reference(r))
        .ok_or_else(|| format!("{at}.reference must be op://vault/item/field"))?;
    let env = text("env")
        .filter(|name| valid_env(name))
        .ok_or_else(|| format!("{at}.env must be an environment variable name"))?;
    if taken.iter().any(|s| s.env == env) {
        return Err(format!("{at}.env: {env} is named by another secret"));
    }
    let hosts = map.get("hosts").and_then(serde_json::Value::as_array);
    let hosts = hosts
        .filter(|list| !list.is_empty())
        .ok_or_else(|| format!("{at}.hosts must list the hosts the secret is for"))?;
    let mut out = Vec::new();
    for host in hosts {
        // A port is not part of it: `srt` terminates TLS per host, whatever the port.
        let valid = host.as_str().and_then(|h| valid_host(h).ok());
        let host = valid
            .filter(|h| !h.contains(':'))
            .ok_or_else(|| format!("{at}.hosts: {host} is not a host name without a port"))?;
        if !out.contains(&host) {
            out.push(host);
        }
    }
    Ok(Secret {
        reference: reference.to_owned(),
        hosts: out,
        env: env.to_owned(),
    })
}

/// `op://` and three or four non-empty parts (vault, item, an optional section, field).
fn valid_reference(reference: &str) -> bool {
    let Some(path) = reference.strip_prefix("op://") else {
        return false;
    };
    let parts: Vec<&str> = path.split('/').collect();
    (3..=4).contains(&parts.len())
        && parts.iter().all(|p| !p.trim().is_empty())
        && !path.chars().any(char::is_control)
}

fn valid_env(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The settings of the user config; invalid parts warn and keep the default.
pub fn parse(config: &serde_json::Value, warnings: &mut Vec<String>) -> Settings {
    let mut out = Settings::default();
    let Some(value) = config.get("sandbox") else {
        return out;
    };
    let Some(map) = value.as_object() else {
        warnings.push("sandbox must be an object; ignored".into());
        return out;
    };
    if let Some(profile) = map.get("profile") {
        match profile.as_str().and_then(Profile::parse) {
            Some(p) => out.profile = p,
            None => warnings.push("sandbox.profile must be none, worktree or offline".into()),
        }
    }
    match map.get("secrets") {
        None => {}
        Some(serde_json::Value::Array(list)) => {
            for (i, entry) in list.iter().enumerate() {
                match secret(&format!("sandbox.secrets[{i}]"), entry, &out.secrets) {
                    Ok(secret) => out.secrets.push(secret),
                    Err(why) => warnings.push(format!("{why}; ignored")),
                }
            }
        }
        Some(_) => warnings.push("sandbox.secrets must be a list; ignored".into()),
    }
    let hosts = match map.get("hosts") {
        None => return out,
        Some(serde_json::Value::Array(list)) => list,
        Some(_) => {
            warnings.push("sandbox.hosts must be a list of host names; ignored".into());
            return out;
        }
    };
    for entry in hosts {
        match entry.as_str().and_then(|h| valid_host(h).ok()) {
            Some(host) => {
                if !out.hosts.contains(&host) {
                    out.hosts.push(host);
                }
            }
            _ => warnings.push(format!("sandbox.hosts: {entry} is not a host name")),
        }
    }
    out
}

/// The settings of `config.json` under `home`, read now.
pub fn settings_of_home(home: Option<&std::path::Path>) -> Settings {
    let config = home
        .and_then(|h| std::fs::read_to_string(crate::settings::config_path(h)).ok())
        .and_then(|t| crate::jsonc::from_str(&t).ok())
        .unwrap_or(serde_json::Value::Null);
    parse(&config, &mut Vec::new())
}

/// The profile of an agent script with the frontmatter value `declared` (`sandbox:`): a script of
/// a repository only tightens the `default`, the user's own replaces it. A script names no
/// secrets, its own neither.
pub fn of_script(
    default: Profile,
    declared: Option<&serde_json::Value>,
    in_repository: bool,
) -> Result<Profile, String> {
    let declared = declared
        .map(|value| {
            if value.get("secrets").is_some() {
                return Err(format!("sandbox.secrets: {SECRETS_USER_ONLY}"));
            }
            let name = value.as_str().unwrap_or_default();
            Profile::parse(name).ok_or_else(|| "sandbox must be none, worktree or offline".into())
        })
        .transpose()?;
    Ok(match in_repository {
        true => resolve(default, None, declared),
        false => resolve(default, declared, None),
    })
}

/// Set for a process that already runs in a sandbox.
pub const ENV_SANDBOXED: &str = "POIMEN_SANDBOXED";

/// The environment variable of every terminal that names its `poimen-server` program.
pub const ENV_SERVER: &str = "POIMEN_SERVER";

/// The harness of a profile for the program `name`.
pub fn harness_name(name: &str) -> &str {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    match !name.is_empty() && name.chars().all(plain) {
        true => name,
        false => "unknown",
    }
}

/// The arguments of `sandbox-run` for `profile`, up to the `--` before the command.
fn run_args(profile: Profile, harness: &str, hosts: &[String]) -> Vec<String> {
    let harness = harness_name(harness);
    let mut args = vec![
        "sandbox-run".to_owned(),
        format!("--profile={}", profile.name()),
        format!("--harness={harness}"),
    ];
    if profile == Profile::Worktree {
        let hosts = hosts.iter().filter_map(|h| valid_host(h).ok());
        args.extend(hosts.map(|h| format!("--allow-host={h}")));
    }
    args.push("--".into());
    args
}

/// [`run_args`] for a start whose directory `root` is decided already, instead of by
/// `sandbox-run` from the one it runs in.
pub fn run_args_in(
    profile: Profile,
    harness: &str,
    hosts: &[String],
    root: &std::path::Path,
) -> Vec<String> {
    let mut args = run_args(profile, harness, hosts);
    args.insert(1, format!("--root={}", root.display()));
    args
}

/// What to put before a command line typed into a POSIX shell so that it runs under `profile`;
/// empty for `none`. A shell without the variable, or a server without `sandbox-run`, fails: the
/// command never runs unsandboxed instead.
pub fn line_prefix(profile: Profile, harness: &str, hosts: &[String]) -> String {
    if profile == Profile::None {
        return String::new();
    }
    let mut line = format!("\"${ENV_SERVER}\" ");
    for arg in run_args(profile, harness, hosts) {
        // A wildcard host is quoted against the shell's globbing.
        match arg.contains('*') {
            true => line.push_str(&format!("'{arg}' ")),
            false => line.push_str(&format!("{arg} ")),
        }
    }
    line
}

/// `argv` under `profile` for a terminal that starts a program without a shell of its own;
/// unchanged for `none`. A shell expands the server's path on the terminal's machine.
pub fn wrap_argv(
    profile: Profile,
    harness: &str,
    hosts: &[String],
    argv: Vec<String>,
) -> Vec<String> {
    if profile == Profile::None {
        return argv;
    }
    let script = format!("exec \"${ENV_SERVER}\" \"$@\"");
    let mut out = vec!["sh".to_owned(), "-c".into(), script, "sh".into()];
    out.extend(run_args(profile, harness, hosts));
    out.extend(argv);
    out
}

#[cfg(test)]
#[path = "sandbox_profile_tests.rs"]
mod tests;
