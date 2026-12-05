//! `poimen skills` (#1344, install and uninstall #1345).

/// `poimen skills list|get|install|uninstall`.
#[derive(Debug, PartialEq, Eq)]
pub enum SkillsCommand {
    List {
        json: bool,
    },
    Get {
        topic: String,
        reference: Option<String>,
        full: bool,
        json: bool,
    },
    /// Writes the guide stubs into the skill directory of `agent`, else of every agent whose
    /// config directory exists; `dry_run` only lists what it would do.
    Install {
        agent: Option<String>,
        dry_run: bool,
        json: bool,
    },
    /// Removes the stubs that still have the hash poimen recorded.
    Uninstall {
        agent: Option<String>,
        json: bool,
    },
}

pub fn parse(args: &[String]) -> Result<super::Command, String> {
    let usage = "usage: poimen skills list [--json] | get <topic> [--reference <name>] [--full] \
                 [--json] | install [--agent <id>] [--dry-run] [--json] | uninstall [--agent <id>] \
                 [--json]";
    let Some((action, rest)) = args.split_first() else {
        return Err(usage.into());
    };
    let (mut json, mut full, mut reference, mut topic) = (false, false, None, None);
    let (mut agent, mut dry_run) = (None, false);
    let writes = action == "install" || action == "uninstall";
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => json = true,
            "--agent" if writes => agent = Some(it.next().ok_or("--agent needs an id")?.clone()),
            "--dry-run" if action == "install" => dry_run = true,
            "--full" if action == "get" => full = true,
            "--reference" if action == "get" => {
                reference = Some(it.next().ok_or("--reference needs a name")?.clone());
            }
            o if o.starts_with('-') => return Err(format!("unknown option `{o}`")),
            w if action == "get" && topic.is_none() => topic = Some(w.to_owned()),
            w => return Err(format!("unexpected argument `{w}`")),
        }
    }
    let cmd = match action.as_str() {
        "list" => SkillsCommand::List { json },
        "get" => {
            if full && reference.is_some() {
                return Err("--full and --reference exclude each other".into());
            }
            SkillsCommand::Get {
                topic: topic.ok_or("missing topic")?,
                reference,
                full,
                json,
            }
        }
        "install" => SkillsCommand::Install {
            agent,
            dry_run,
            json,
        },
        "uninstall" => SkillsCommand::Uninstall { agent, json },
        other => return Err(format!("unknown skills command `{other}`\n{usage}")),
    };
    Ok(super::Command::Skills(cmd))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Result<super::super::Command, String> {
        let v: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        super::super::parse(&v)
    }

    #[test]
    fn parses_list_and_get() {
        use super::super::Command::Skills;
        assert_eq!(
            p(&["skills", "list"]),
            Ok(Skills(SkillsCommand::List { json: false }))
        );
        assert_eq!(
            p(&["skills", "get", "poimen", "--reference", "mcp", "--json"]),
            Ok(Skills(SkillsCommand::Get {
                topic: "poimen".into(),
                reference: Some("mcp".into()),
                full: false,
                json: true
            }))
        );
        assert!(p(&["skills"]).is_err());
        assert!(p(&["skills", "get"]).is_err());
        assert!(p(&["skills", "get", "a", "--full", "--reference", "b"]).is_err());
        assert!(p(&["skills", "list", "x"]).is_err());
        assert!(p(&["--machine", "m", "skills", "list"]).is_err());
    }

    #[test]
    fn parses_install_and_uninstall() {
        use super::super::Command::Skills;
        assert_eq!(
            p(&["skills", "install"]),
            Ok(Skills(SkillsCommand::Install {
                agent: None,
                dry_run: false,
                json: false
            }))
        );
        assert_eq!(
            p(&[
                "skills",
                "install",
                "--agent",
                "copilot",
                "--dry-run",
                "--json"
            ]),
            Ok(Skills(SkillsCommand::Install {
                agent: Some("copilot".into()),
                dry_run: true,
                json: true
            }))
        );
        assert_eq!(
            p(&["skills", "uninstall", "--agent", "claude"]),
            Ok(Skills(SkillsCommand::Uninstall {
                agent: Some("claude".into()),
                json: false
            }))
        );
        assert!(p(&["skills", "install", "--agent"]).is_err());
        assert!(p(&["skills", "uninstall", "--dry-run"]).is_err());
        assert!(p(&["skills", "get", "poimen", "--agent", "x"]).is_err());
        assert!(p(&["skills", "install", "x"]).is_err());
        assert!(p(&["--machine", "m", "skills", "install"]).is_err());
    }
}
