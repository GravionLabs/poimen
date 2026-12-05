//! `poimen skills` (#1344).

/// `poimen skills list|get`.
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
}

pub fn parse(args: &[String]) -> Result<super::Command, String> {
    let usage =
        "usage: poimen skills list [--json] | get <topic> [--reference <name>] [--full] [--json]";
    let Some((action, rest)) = args.split_first() else {
        return Err(usage.into());
    };
    let (mut json, mut full, mut reference, mut topic) = (false, false, None, None);
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => json = true,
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
}
