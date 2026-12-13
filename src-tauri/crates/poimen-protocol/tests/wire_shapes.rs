//! Every wire shape of the crate has a parsing test: a public type that derives `Serialize` or `Deserialize` is
//! named by the test code of the crate. A new one without a test fails; [`UNTESTED`] may only shrink.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// The wire types that had no test of their own when this check came in. Never add to it.
const UNTESTED: &[&str] = &[
    "AgentGrants",
    "AgentWriteNotice",
    "CleanupLeft",
    "CleanupRemoved",
    "ErrorBody",
    "GrantSpace",
    "Hibernated",
    "LayoutPane",
    "MergedPull",
    "RepoListItem",
    "ReportedWindow",
    "Request",
    "ResourcePeak",
    "ResourceSample",
    "RunCommandKind",
    "ScheduleAlert",
    "ScheduleResult",
    "ScheduleRun",
    "ScriptInfo",
    "ScriptInputInfo",
    "ServerShutdown",
    "SpaceClose",
    "SpaceCreated",
    "SpaceRename",
    "StatusChange",
    "TabPlace",
    "TaskIssue",
    "TerminalClose",
    "TerminalInput",
    "TerminalRename",
    "TerminalStatus",
    "TrustCommand",
];

/// The words of a line, `::`-paths and generics split apart.
fn words(line: &str) -> impl Iterator<Item = &str> {
    line.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| !w.is_empty())
}

/// The public structs and enums of a source file that derive a serde trait.
fn wire_types(source: &str) -> Vec<String> {
    let mut found = Vec::new();
    // The attributes before an item, joined: a `derive` may take several lines.
    let mut attributes = String::new();
    let mut in_attribute = false;
    for line in source.lines().map(str::trim) {
        if in_attribute || line.starts_with("#[") {
            attributes.push_str(line);
            in_attribute = !line.ends_with(']');
        } else if !line.starts_with("//") && !line.is_empty() {
            let name = line
                .strip_prefix("pub struct ")
                .or_else(|| line.strip_prefix("pub enum "))
                .and_then(|rest| words(rest).next());
            if let Some(name) = name
                && attributes.contains("derive(")
                && words(&attributes).any(|w| w == "Serialize" || w == "Deserialize")
            {
                found.push(name.to_string());
            }
            attributes.clear();
        }
    }
    found
}

/// Production code and test code of a source file: an inline `mod tests { .. }` ends the file.
fn split_tests(source: &str) -> (&str, &str) {
    match source
        .match_indices("#[cfg(test)]\nmod ")
        .find(|(at, start)| {
            let header = source[at + start.len()..].lines().next().unwrap_or("");
            header.ends_with('{')
        }) {
        Some((at, _)) => source.split_at(at),
        None => (source, ""),
    }
}

/// The wire types that no test code names; an import does not count.
fn untested(sources: &[String], tests: &[String]) -> BTreeSet<String> {
    let mut named = BTreeSet::new();
    for text in tests {
        let mut in_use = false;
        for line in text.lines().map(str::trim) {
            in_use |= line.starts_with("use ") || line.starts_with("pub use ");
            if !in_use && !line.starts_with("//") {
                named.extend(words(line));
            }
            in_use &= !line.ends_with(';');
        }
    }
    sources
        .iter()
        .flat_map(|s| wire_types(s))
        .filter(|name| !named.contains(name.as_str()))
        .collect()
}

fn rust_files(dir: &Path, found: &mut Vec<(String, String)>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let text = fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
            found.push((name, text));
        }
    }
}

#[test]
fn every_wire_type_has_a_parsing_test() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let (mut sources, mut tests) = (Vec::new(), Vec::new());
    let mut files = Vec::new();
    rust_files(&root.join("src"), &mut files);
    for (name, text) in files {
        if name.contains("tests") {
            tests.push(text);
        } else {
            let (production, test) = split_tests(&text);
            sources.push(production.to_string());
            tests.push(test.to_string());
        }
    }
    let mut files = Vec::new();
    rust_files(&root.join("tests"), &mut files);
    // This file names the untested types itself.
    tests.extend(
        files
            .into_iter()
            .filter(|(name, _)| name != "wire_shapes.rs")
            .map(|(_, text)| text),
    );

    let missing = untested(&sources, &tests);
    let listed: BTreeSet<String> = UNTESTED.iter().map(|n| n.to_string()).collect();
    let new: Vec<_> = missing.difference(&listed).collect();
    assert!(
        new.is_empty(),
        "wire types without a parsing test: {new:?}. Add a parsing test that names the type \
         (src/lib_tests.rs or tests/)."
    );
    let stale: Vec<_> = listed.difference(&missing).collect();
    assert!(
        stale.is_empty(),
        "tested or removed now: {stale:?}. Remove the names from UNTESTED in tests/wire_shapes.rs."
    );
}

#[test]
fn a_wire_type_without_a_test_is_found() {
    let source = r#"
#[derive(Debug, Serialize)]
pub struct Tested;
/// Docs.
#[derive(
    Debug,
    serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Imported {}
#[derive(Debug, Serialize)]
pub struct Probe<T>(T);
#[derive(Debug, Clone)]
pub struct NotOnTheWire;
"#;
    let test = "use super::{\n    Imported,\n};\nfn t() { serde_json::to_string(&Tested); }\n";
    let found = untested(&[source.to_string()], &[test.to_string()]);
    assert_eq!(found.into_iter().collect::<Vec<_>>(), ["Imported", "Probe"]);
}
