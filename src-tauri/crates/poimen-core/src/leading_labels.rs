//! The leading labels of an issue (`github.leadingLabels`): the labels that lead an issue row as a
//! colored badge, in order. A user setting in `config.json`, replaced per repository by the project
//! file's `github.leadingLabels`. The default list is `leading-labels.json`, which the app's tests
//! read too, so Rust and TypeScript start from the same list.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The tones a leading label can have; each is a badge color of the app.
pub const TONES: [&str; 6] = [
    "primary", "success", "warning", "danger", "accent", "neutral",
];

/// One leading label: the label name (matched in any case) and the tone of its badge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeadingLabel {
    pub name: String,
    pub tone: String,
    /// Name of an icon of the app; the app gives the default levels one without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

const DEFAULTS: &str = include_str!("leading-labels.json");

/// `objective`, `epic`, `feature`, `pbi`, `task`, `bug` and `issue`, in this order.
pub fn defaults() -> Vec<LeadingLabel> {
    serde_json::from_str(DEFAULTS).expect("leading-labels.json is a valid list")
}

/// A `leadingLabels` list. An entry without a name, or with a name listed before (any case), warns
/// and is skipped; a missing tone is `neutral`, an unknown one warns and becomes `neutral`. `None`
/// when the value is not a list.
pub fn parse(value: &Value, at: &str, warnings: &mut Vec<String>) -> Option<Vec<LeadingLabel>> {
    let Some(list) = value.as_array() else {
        warnings.push(format!("{at} must be a list of {{ name, tone }} entries"));
        return None;
    };
    let mut out: Vec<LeadingLabel> = Vec::new();
    for (i, entry) in list.iter().enumerate() {
        let Some(name) = entry["name"]
            .as_str()
            .map(str::trim)
            .filter(|n| !n.is_empty())
        else {
            warnings.push(format!("{at}[{i}] needs a name; skipped"));
            continue;
        };
        if out.iter().any(|l| l.name.eq_ignore_ascii_case(name)) {
            warnings.push(format!("{at}[{i}]: {name} is listed twice; skipped"));
            continue;
        }
        let tone = match &entry["tone"] {
            Value::Null => "neutral",
            t => match t.as_str().filter(|t| TONES.contains(t)) {
                Some(t) => t,
                None => {
                    warnings.push(format!(
                        "{at}[{i}]: the tone of {name} must be one of {}; using neutral",
                        TONES.join(", ")
                    ));
                    "neutral"
                }
            },
        };
        out.push(LeadingLabel {
            name: name.to_owned(),
            tone: tone.to_owned(),
            icon: crate::label_icons::parse_icon(&entry["icon"], &format!("{at}[{i}]"), warnings),
        });
    }
    Some(out)
}

/// The user's `github.leadingLabels` from the text of `config.json`; `None` when absent, not a list
/// or the text does not parse.
pub fn from_config_text(text: &str) -> Option<Vec<LeadingLabel>> {
    let root: Value = serde_json::from_str(text).ok()?;
    parse(
        root.get("github")?.get("leadingLabels")?,
        "",
        &mut Vec::new(),
    )
}

/// The list of a repository: the project file's, else the user's, else the defaults.
pub fn resolve(
    project: Option<Vec<LeadingLabel>>,
    user: Option<Vec<LeadingLabel>>,
) -> Vec<LeadingLabel> {
    project.or(user).unwrap_or_else(defaults)
}

/// The list of the repository at `root` (its top level): its project file, else `config.json` under
/// `home`, else the defaults. Only labels change, nothing runs, so the project file needs no trust.
pub fn for_root(root: &str, home: Option<&Path>) -> Vec<LeadingLabel> {
    let project = crate::trust::Sources::read(root)
        .project
        .and_then(|(path, text)| {
            crate::project::parse(&path, &text, crate::project::platform())
                .config
                .leading_labels
        });
    let user = home
        .and_then(|h| std::fs::read_to_string(crate::settings::config_path(h)).ok())
        .and_then(|text| from_config_text(&text));
    resolve(project, user)
}

/// The leading label of an issue: the first entry of `list` (in list order) among `labels`.
pub fn leading<'a>(labels: &[String], list: &'a [LeadingLabel]) -> Option<&'a LeadingLabel> {
    list.iter()
        .find(|l| labels.iter().any(|x| x.eq_ignore_ascii_case(&l.name)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn names(list: &[LeadingLabel]) -> Vec<&str> {
        list.iter().map(|l| l.name.as_str()).collect()
    }

    fn label(name: &str, tone: &str) -> LeadingLabel {
        LeadingLabel {
            name: name.into(),
            tone: tone.into(),
            icon: None,
        }
    }

    fn strings(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn the_default_list_leads_with_objective_and_ends_with_issue() {
        let d = defaults();
        assert_eq!(
            names(&d),
            [
                "objective",
                "epic",
                "feature",
                "pbi",
                "task",
                "bug",
                "issue"
            ]
        );
        assert_eq!(d[1], label("epic", "accent"));
        assert_eq!(d[5], label("bug", "danger"));
        assert!(d.iter().all(|l| TONES.contains(&l.tone.as_str())));
    }

    #[test]
    fn the_first_listed_label_leads_in_list_order_not_label_order() {
        let d = defaults();
        let lead = leading(&strings(&["bug", "x", "Objective"]), &d);
        assert_eq!(lead, Some(&label("objective", "success")));
        assert_eq!(
            leading(&strings(&["PBI"]), &d).map(|l| l.name.as_str()),
            Some("pbi")
        );
    }

    #[test]
    fn an_issue_without_a_listed_label_has_no_leading_label() {
        let d = defaults();
        assert_eq!(leading(&strings(&["documentation", "other"]), &d), None);
        assert_eq!(leading(&[], &d), None);
        assert_eq!(leading(&strings(&["epic"]), &[]), None);
    }

    #[test]
    fn a_list_parses_with_its_order_and_tones() {
        let mut w = Vec::new();
        let list = parse(
            &json!([{"name": "Initiative", "tone": "accent"}, {"name": "story"}]),
            "github.leadingLabels",
            &mut w,
        )
        .unwrap();
        assert_eq!(
            list,
            [label("Initiative", "accent"), label("story", "neutral")]
        );
        assert!(w.is_empty());
        assert_eq!(parse(&json!([]), "x", &mut w), Some(vec![]));
    }

    #[test]
    fn invalid_entries_warn_and_a_value_that_is_no_list_is_none() {
        let mut w = Vec::new();
        let list = parse(
            &json!([{"tone": "primary"}, {"name": "a", "tone": "pink"}, {"name": "A"}, 3]),
            "github.leadingLabels",
            &mut w,
        )
        .unwrap();
        assert_eq!(list, [label("a", "neutral")]);
        assert_eq!(w.len(), 4, "{w:?}");
        assert!(w[1].contains("tone of a"), "{w:?}");
        let mut w = Vec::new();
        assert_eq!(parse(&json!("epic"), "github.leadingLabels", &mut w), None);
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn the_project_list_replaces_the_users_which_replaces_the_defaults() {
        let user = Some(vec![label("u", "primary")]);
        let project = Some(vec![label("p", "danger")]);
        assert_eq!(names(&resolve(project.clone(), user.clone())), ["p"]);
        assert_eq!(names(&resolve(None, user)), ["u"]);
        assert_eq!(resolve(None, None), defaults());
        assert_eq!(resolve(Some(vec![]), None), []);
    }

    #[test]
    fn the_config_text_gives_the_users_list_or_none() {
        let text = r#"{"github":{"leadingLabels":[{"name":"story","tone":"primary"}]}}"#;
        assert_eq!(
            from_config_text(text),
            Some(vec![label("story", "primary")])
        );
        assert_eq!(from_config_text("{}"), None);
        assert_eq!(from_config_text(r#"{"github":{"leadingLabels":1}}"#), None);
        assert_eq!(from_config_text("not json"), None);
    }

    #[test]
    fn a_repository_reads_its_project_file_then_the_user_config() {
        let repo = crate::test_dir::TestDir::new("leading-repo");
        let home = crate::test_dir::TestDir::new("leading-home");
        let root = repo.to_str().unwrap();
        assert_eq!(for_root(root, Some(&home)), defaults());

        let config = crate::settings::config_path(&home);
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        let user = r#"{"github":{"leadingLabels":[{"name":"story","tone":"primary"}]}}"#;
        std::fs::write(&config, user).unwrap();
        assert_eq!(names(&for_root(root, Some(&home))), ["story"]);

        let project = repo.join(crate::project::PROJECT_FILE);
        std::fs::create_dir_all(project.parent().unwrap()).unwrap();
        let text = r#"{"github":{"leadingLabels":[{"name":"goal","tone":"success"}]}}"#;
        std::fs::write(&project, text).unwrap();
        assert_eq!(for_root(root, Some(&home)), [label("goal", "success")]);
    }
}
