//! Icons and tones of labels: `github.labelIcons` for any label and the `icon` of a
//! `github.leadingLabels` entry. The icon names are the app's closed icon set, so the app checks
//! them; here they are only text.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::leading_labels::{LeadingLabel, TONES};

/// An icon and tone for one label (matched in any case).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LabelIcon {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<String>,
}

/// An icon name the configuration uses, and the file and key it is in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IconUse {
    pub at: String,
    pub label: String,
    pub icon: String,
}

/// The `icon` of an entry; anything but a non-empty string warns.
pub(crate) fn parse_icon(value: &Value, at: &str, warnings: &mut Vec<String>) -> Option<String> {
    if value.is_null() {
        return None;
    }
    let icon = value.as_str().map(str::trim).filter(|i| !i.is_empty());
    if icon.is_none() {
        warnings.push(format!("{at}: icon must be an icon name; skipped"));
    }
    icon.map(str::to_owned)
}

/// A `labelIcons` list. An entry without a label, or with a label listed before (any case), warns
/// and is skipped; an unknown tone warns and is left out.
pub fn parse(value: &Value, at: &str, warnings: &mut Vec<String>) -> Vec<LabelIcon> {
    let Some(list) = value.as_array() else {
        warnings.push(format!(
            "{at} must be a list of {{ label, icon, tone }} entries"
        ));
        return Vec::new();
    };
    let mut out: Vec<LabelIcon> = Vec::new();
    for (i, entry) in list.iter().enumerate() {
        let Some(label) = entry["label"]
            .as_str()
            .map(str::trim)
            .filter(|l| !l.is_empty())
        else {
            warnings.push(format!("{at}[{i}] needs a label; skipped"));
            continue;
        };
        if out.iter().any(|l| l.label.eq_ignore_ascii_case(label)) {
            warnings.push(format!("{at}[{i}]: {label} is listed twice; skipped"));
            continue;
        }
        let tone = match &entry["tone"] {
            Value::Null => None,
            t => {
                let tone = t.as_str().filter(|t| TONES.contains(t));
                if tone.is_none() {
                    warnings.push(format!(
                        "{at}[{i}]: the tone of {label} must be one of {}",
                        TONES.join(", ")
                    ));
                }
                tone.map(str::to_owned)
            }
        };
        out.push(LabelIcon {
            label: label.to_owned(),
            icon: parse_icon(&entry["icon"], &format!("{at}[{i}]"), warnings),
            tone,
        });
    }
    out
}

/// `leadingLabels` and `labelIcons` of the `github` object of the project file `file`.
pub(crate) fn parse_project(
    github: &Value,
    file: &str,
    out: &mut Vec<String>,
) -> (Option<Vec<LeadingLabel>>, Vec<LabelIcon>) {
    let mut warnings = Vec::new();
    let mut leading = None;
    let mut icons = Vec::new();
    if !github["leadingLabels"].is_null() {
        let at = "github.leadingLabels";
        leading = crate::leading_labels::parse(&github["leadingLabels"], at, &mut warnings);
    }
    if !github["labelIcons"].is_null() {
        icons = parse(&github["labelIcons"], "github.labelIcons", &mut warnings);
    }
    out.extend(warnings.into_iter().map(|w| format!("{file}: {w}")));
    (leading, icons)
}

/// The user's list with the project's entries in place of those of the same label.
pub fn merge(user: Vec<LabelIcon>, project: Vec<LabelIcon>) -> Vec<LabelIcon> {
    let mut out = user;
    out.retain(|u| {
        !project
            .iter()
            .any(|p| p.label.eq_ignore_ascii_case(&u.label))
    });
    out.extend(project);
    out
}

/// The project file of the repository at `root`: its path and parsed lists.
fn project(root: &str) -> Option<(String, crate::project::ProjectConfig)> {
    crate::trust::Sources::read(root)
        .project
        .map(|(path, text)| {
            let loaded = crate::project::parse(&path, &text, crate::project::platform());
            (path, loaded.config)
        })
}

/// The `github` object of the user's `config.json` under `home`.
fn user_github(home: Option<&Path>) -> Value {
    home.and_then(|h| std::fs::read_to_string(crate::settings::config_path(h)).ok())
        .and_then(|text| crate::jsonc::from_str::<Value>(&text).ok())
        .map(|mut root| root["github"].take())
        .unwrap_or_default()
}

/// The entries of the repository at `root`. Only labels change, so the project file needs no trust.
pub fn for_root(root: &str, home: Option<&Path>) -> Vec<LabelIcon> {
    let user = user_github(home);
    let user = match &user["labelIcons"] {
        Value::Null => Vec::new(),
        list => parse(list, "", &mut Vec::new()),
    };
    merge(
        user,
        project(root)
            .map(|(_, c)| c.label_icons)
            .unwrap_or_default(),
    )
}

fn uses(at: &str, leading: &[LeadingLabel], icons: &[LabelIcon]) -> Vec<IconUse> {
    let leading = leading.iter().map(|l| ("leadingLabels", &l.name, &l.icon));
    let icons = icons.iter().map(|l| ("labelIcons", &l.label, &l.icon));
    leading
        .chain(icons)
        .filter_map(|(key, label, icon)| {
            Some(IconUse {
                at: format!("{at}: github.{key}"),
                label: label.clone(),
                icon: icon.clone()?,
            })
        })
        .collect()
}

/// Every icon name of the user's `config.json` and of the project files of `roots`.
pub fn configured(roots: &[String], home: Option<&Path>) -> Vec<IconUse> {
    let user = user_github(home);
    let mut ignored = Vec::new();
    let leading = crate::leading_labels::parse(&user["leadingLabels"], "", &mut ignored);
    let icons = parse(&user["labelIcons"], "", &mut ignored);
    let mut out = uses("config.json", &leading.unwrap_or_default(), &icons);
    for (i, root) in roots.iter().enumerate() {
        if roots[..i].contains(root) {
            continue;
        }
        if let Some((path, c)) = project(root) {
            let leading = c.leading_labels.unwrap_or_default();
            out.extend(uses(&path, &leading, &c.label_icons));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn entry(label: &str, icon: Option<&str>, tone: Option<&str>) -> LabelIcon {
        LabelIcon {
            label: label.into(),
            icon: icon.map(Into::into),
            tone: tone.map(Into::into),
        }
    }

    #[test]
    fn a_list_parses_and_invalid_parts_warn() {
        let mut w = Vec::new();
        let list = parse(
            &json!([
                {"label": "interactive", "icon": "hand", "tone": "warning"},
                {"icon": "bug"},
                {"label": "Interactive"},
                {"label": "a", "icon": 3, "tone": "pink"},
            ]),
            "github.labelIcons",
            &mut w,
        );
        assert_eq!(
            list,
            [
                entry("interactive", Some("hand"), Some("warning")),
                entry("a", None, None)
            ]
        );
        assert_eq!(w.len(), 4, "{w:?}");
        let mut w = Vec::new();
        assert_eq!(parse(&json!({}), "github.labelIcons", &mut w), []);
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn project_entries_replace_the_users_of_the_same_label() {
        let user = vec![
            entry("a", Some("bug"), None),
            entry("b", Some("hand"), None),
        ];
        assert_eq!(
            merge(user, vec![entry("A", Some("layers"), None)]),
            [
                entry("b", Some("hand"), None),
                entry("A", Some("layers"), None)
            ]
        );
    }

    #[test]
    fn a_repository_merges_its_project_file_with_the_user_config() {
        let repo = crate::test_dir::TestDir::new("icons-repo");
        let home = crate::test_dir::TestDir::new("icons-home");
        let root = repo.to_str().unwrap().to_owned();
        assert_eq!(for_root(&root, Some(&home)), []);

        let config = crate::settings::config_path(&home);
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        let user = r#"{"github":{"labelIcons":[{"label":"a","icon":"bug"}],
            "leadingLabels":[{"name":"story","icon":"nope"}]}}"#;
        std::fs::write(&config, user).unwrap();
        let project = repo.join(crate::project::PROJECT_FILE);
        std::fs::create_dir_all(project.parent().unwrap()).unwrap();
        let text = r#"{"github":{"labelIcons":[{"label":"b","icon":"hand"}],
            "leadingLabels":[{"name":"goal","icon":"target"}]}}"#;
        std::fs::write(&project, text).unwrap();

        assert_eq!(
            for_root(&root, Some(&home)),
            [
                entry("a", Some("bug"), None),
                entry("b", Some("hand"), None)
            ]
        );
        let used = configured(&[root.clone(), root], Some(&home));
        let names: Vec<_> = used.iter().map(|u| u.icon.as_str()).collect();
        assert_eq!(names, ["nope", "bug", "target", "hand"]);
        assert_eq!(used[0].at, "config.json: github.leadingLabels");
        assert_eq!(used[0].label, "story");
        assert!(used[2].at.ends_with(": github.leadingLabels"));
    }
}
