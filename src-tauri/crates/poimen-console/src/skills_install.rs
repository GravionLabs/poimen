//! `poimen skills install|uninstall` (#1345): the guide stubs of `poimen_core::skill_stubs` in the
//! skill directory of an agent (`skillsDir` of its harness). No server is needed.

use std::io::Write;
use std::path::{Path, PathBuf};

use poimen_core::harness::Harness;
use poimen_core::skill_stubs::{self, Action, Outcome, agent_present};
use serde_json::json;

use crate::skills::Error;

fn targets(
    harnesses: &[Harness],
    home: &Path,
    agent: Option<&str>,
    pick: impl Fn(&Path) -> bool,
) -> Result<Vec<(String, PathBuf)>, Error> {
    skill_stubs::targets(harnesses, home, agent, pick).map_err(Error::Usage)
}

fn label(a: &Action) -> (&'static str, Option<&str>) {
    match a {
        Action::Write => ("write", None),
        Action::Update => ("update", None),
        Action::Unchanged => ("unchanged", None),
        Action::Remove => ("remove", None),
        Action::Missing => ("missing", None),
        Action::Skip { reason } => ("skip", Some(reason)),
    }
}

fn print(
    results: &[(String, PathBuf, Vec<Outcome>)],
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Error> {
    if json {
        let agents: Vec<_> = results
            .iter()
            .map(|(agent, dir, files)| json!({"agent": agent, "dir": dir, "files": files}))
            .collect();
        writeln!(out, "{}", json!({ "agents": agents }))?;
        return Ok(());
    }
    for (agent, dir, files) in results {
        writeln!(out, "{agent}  {}", dir.display())?;
        for f in files {
            let (action, note) = label(&f.action);
            match note {
                Some(n) => writeln!(out, "  {action:<10} {}  ({n})", f.path.display())?,
                None => writeln!(out, "  {action:<10} {}", f.path.display())?,
            }
        }
    }
    Ok(())
}

/// Install: every target with the core's stubs (`dry_run`: the plan only).
pub fn install(
    harnesses: &[Harness],
    home: &Path,
    agent: Option<&str>,
    dry_run: bool,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Error> {
    let targets = targets(harnesses, home, agent, agent_present)?;
    if targets.is_empty() {
        return Err(Error::Usage(
            "no agent config directory found (~/.claude, ~/.copilot, ...); name one with --agent <id>"
                .into(),
        ));
    }
    let stubs = skill_stubs::stubs();
    let mut results = Vec::new();
    for (id, dir) in targets {
        let files = if dry_run {
            skill_stubs::plan(&dir, &stubs)?
        } else {
            skill_stubs::install(&dir, &stubs)?
        };
        results.push((id, dir, files));
    }
    print(&results, json, out)
}

/// Uninstall: every target with a manifest (or the named agent).
pub fn uninstall(
    harnesses: &[Harness],
    home: &Path,
    agent: Option<&str>,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Error> {
    let mut results = Vec::new();
    for (id, dir) in targets(harnesses, home, agent, skill_stubs::installed)? {
        let files = skill_stubs::uninstall(&dir)?;
        results.push((id, dir, files));
    }
    if results.is_empty() && !json {
        writeln!(out, "no poimen skill stubs installed")?;
        return Ok(());
    }
    print(&results, json, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_pick_present_agents_and_drop_a_shared_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        std::fs::create_dir(home.join(".claude")).unwrap();
        let mut hs = poimen_core::harness::default_harnesses();
        let mut twin = hs[0].clone();
        twin.id = "twin".into();
        hs.push(twin);
        let t = targets(&hs, home, None, agent_present).unwrap();
        assert_eq!(t, [("claude".to_owned(), home.join(".claude/skills"))]);
        let t = targets(&hs, home, Some("copilot"), agent_present).unwrap();
        assert_eq!(t, [("copilot".to_owned(), home.join(".copilot/skills"))]);
        assert!(matches!(
            targets(&hs, home, Some("nope"), agent_present),
            Err(Error::Usage(_))
        ));
        hs[0].skills_dir = None;
        assert!(matches!(
            targets(&hs, home, Some("claude"), agent_present),
            Err(Error::Usage(_))
        ));
    }
}
