//! Sandbox profiles (ADR 0044): their names, the user's settings (`sandbox` in `config.json`) and
//! which profile a start gets.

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
}

/// A host name, or `*.` and a host name; it goes into a command line and the allowlist.
fn is_host(host: &str) -> bool {
    let name = host.strip_prefix("*.").unwrap_or(host);
    name.contains('.')
        && !name.starts_with(['.', '-'])
        && !name.ends_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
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
    let hosts = match map.get("hosts") {
        None => return out,
        Some(serde_json::Value::Array(list)) => list,
        Some(_) => {
            warnings.push("sandbox.hosts must be a list of host names; ignored".into());
            return out;
        }
    };
    for entry in hosts {
        match entry.as_str().map(|h| h.trim().to_ascii_lowercase()) {
            Some(host) if is_host(&host) => {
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
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(serde_json::Value::Null);
    parse(&config, &mut Vec::new())
}

/// The profile of an agent script with the frontmatter value `declared` (`sandbox:`): a script of
/// a repository only tightens the `default`, the user's own replaces it.
pub fn of_script(
    default: Profile,
    declared: Option<&str>,
    in_repository: bool,
) -> Result<Profile, String> {
    let declared = declared
        .map(|name| Profile::parse(name).ok_or("sandbox must be none, worktree or offline"))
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

/// The arguments of `sandbox-run` for `profile`, up to the `--` before the command.
fn run_args(profile: Profile, harness: &str, hosts: &[String]) -> Vec<String> {
    let plain = !harness.is_empty()
        && harness
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let harness = if plain { harness } else { "unknown" };
    let mut args = vec![
        "sandbox-run".to_owned(),
        format!("--profile={}", profile.name()),
        format!("--harness={harness}"),
    ];
    if profile == Profile::Worktree {
        let hosts = hosts.iter().filter(|h| is_host(h));
        args.extend(hosts.map(|h| format!("--allow-host={h}")));
    }
    args.push("--".into());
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
