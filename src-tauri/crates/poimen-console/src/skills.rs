//! `poimen skills list|get` (#1344): the agent guides compiled into the binary. They live in
//! `skills/<topic>/` of this crate (ADR 0021: one source). No server is needed.

use std::io::Write;

use serde_json::json;

use crate::cli::SkillsCommand;

/// One guide: the core text and its named references.
pub struct Guide {
    pub topic: &'static str,
    /// The name of the same skill over MCP (`skill://<name>/SKILL.md`, #1303).
    pub skill: &'static str,
    pub description: &'static str,
    pub summary: &'static str,
    pub text: &'static str,
    pub references: &'static [(&'static str, &'static str)],
}

pub const GUIDES: &[Guide] = &[Guide {
    topic: "poimen",
    skill: "poimen-orchestrate",
    description: "Lead other agents through poimen: start workers in spaces and worktrees, wait for them, read and report their results, and the grant rules. Use when a task splits across agents.",
    summary: "poimen console: spaces, tabs, terminals, agent sessions and the MCP server",
    text: include_str!("../skills/poimen/GUIDE.md"),
    references: &[
        ("commands", include_str!("../skills/poimen/commands.md")),
        ("sessions", include_str!("../skills/poimen/sessions.md")),
        ("mcp", include_str!("../skills/poimen/mcp.md")),
    ],
}];

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// A usage error (exit 2) or a write error (exit 1).
#[derive(Debug)]
pub enum Error {
    Usage(String),
    Io(std::io::Error),
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

/// The topics, and the references of each, as text.
fn listing() -> String {
    let mut s = String::new();
    for g in GUIDES {
        s.push_str(&format!("{}  {}\n", g.topic, g.summary));
        for (name, _) in g.references {
            s.push_str(&format!("  --reference {name}\n"));
        }
    }
    s
}

/// The references a core guide names: `poimen skills get <topic> --reference <name>`.
pub fn named_references(guide: &Guide) -> Vec<String> {
    let marker = format!("poimen skills get {} --reference ", guide.topic);
    guide
        .text
        .match_indices(&marker)
        .map(|(i, m)| {
            guide.text[i + m.len()..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect()
        })
        .collect()
}

/// Runs a `poimen skills` command; install and uninstall need `home` (the harnesses of its
/// `config.json` name the skill directories).
pub fn run(
    cmd: &SkillsCommand,
    home: Option<&std::path::Path>,
    out: &mut dyn Write,
) -> Result<(), Error> {
    let home_and_harnesses = || {
        let home = home.ok_or_else(|| Error::Io(std::io::Error::other("no home directory")))?;
        Ok::<_, Error>((home, poimen_client::agent::harnesses_of(Some(home))))
    };
    match cmd {
        SkillsCommand::Install {
            agent,
            dry_run,
            json,
        } => {
            let (home, hs) = home_and_harnesses()?;
            crate::skills_install::install(&hs, home, agent.as_deref(), *dry_run, *json, out)
        }
        SkillsCommand::Uninstall { agent, json } => {
            let (home, hs) = home_and_harnesses()?;
            crate::skills_install::uninstall(&hs, home, agent.as_deref(), *json, out)
        }
        SkillsCommand::List { json } => {
            if *json {
                let topics: Vec<_> = GUIDES
                    .iter()
                    .map(|g| {
                        json!({
                            "topic": g.topic,
                            "summary": g.summary,
                            "references": g.references.iter().map(|(n, _)| n).collect::<Vec<_>>(),
                        })
                    })
                    .collect();
                writeln!(
                    out,
                    "{}",
                    json!({"version": VERSION, "topics": topics, "next": "poimen skills get <topic>"})
                )?;
            } else {
                write!(out, "{}", listing())?;
                writeln!(
                    out,
                    "\nNext: poimen skills get {}\npoimen {VERSION}",
                    GUIDES[0].topic
                )?;
            }
            Ok(())
        }
        SkillsCommand::Get {
            topic,
            reference,
            full,
            json,
        } => get(topic, reference.as_deref(), *full, *json, out),
    }
}

fn get(
    topic: &str,
    reference: Option<&str>,
    full: bool,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Error> {
    let guide = GUIDES
        .iter()
        .find(|g| g.topic == topic)
        .ok_or_else(|| Error::Usage(format!("unknown topic `{topic}`; topics:\n{}", listing())))?;
    let (text, next) = match reference {
        Some(name) => {
            let (_, text) = guide
                .references
                .iter()
                .find(|(n, _)| *n == name)
                .ok_or_else(|| {
                    let names: Vec<_> = guide.references.iter().map(|(n, _)| *n).collect();
                    Error::Usage(format!(
                        "unknown reference `{name}` of `{topic}`; references: {}",
                        names.join(", ")
                    ))
                })?;
            (
                (*text).to_owned(),
                "do what the reference describes; `poimen skills list` shows the other guides"
                    .to_owned(),
            )
        }
        None if full => {
            let mut all = guide.text.trim_end().to_owned();
            for (_, t) in guide.references {
                all.push_str("\n\n");
                all.push_str(t.trim_end());
            }
            (
                all,
                "do the task; `poimen ls` shows the spaces and terminals".to_owned(),
            )
        }
        None => (
            guide.text.to_owned(),
            guide.references.first().map_or_else(
                || "do the task".to_owned(),
                |(n, _)| format!("poimen skills get {topic} --reference {n}"),
            ),
        ),
    };
    if json {
        let mut v = json!({"topic": topic, "version": VERSION, "text": text, "next": next});
        if let Some(r) = reference {
            v["reference"] = json!(r);
        }
        writeln!(out, "{v}")?;
    } else {
        writeln!(out, "{}\n\nNext: {next}\npoimen {VERSION}", text.trim_end())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stub_topics_of_the_core_are_the_guides() {
        let core: Vec<_> = poimen_core::skill_stubs::TOPICS
            .iter()
            .map(|t| (t.topic, t.summary))
            .collect();
        let guides: Vec<_> = GUIDES.iter().map(|g| (g.topic, g.summary)).collect();
        assert_eq!(core, guides);
    }

    #[test]
    fn every_reference_a_guide_names_exists_and_is_named() {
        for g in GUIDES {
            let named = named_references(g);
            for n in &named {
                assert!(
                    g.references.iter().any(|(r, _)| r == n),
                    "guide `{}` names the missing reference `{n}`",
                    g.topic
                );
            }
            for (r, _) in g.references {
                assert!(
                    named.iter().any(|n| n == r),
                    "reference `{r}` of `{}` is not named in its guide",
                    g.topic
                );
            }
        }
    }
}
