//! Classes of changed files for the line counts of the Changes header: source, tests and
//! generated. Pure rules plus one `git check-attr` read for `linguist-generated`.

use serde::Serialize;
use std::collections::HashSet;

use crate::changes::{ChangedFile, nul_list, text};
use crate::git::run_bytes;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    #[default]
    Source,
    Tests,
    Generated,
}

const LOCKFILES: [&str; 12] = [
    "pnpm-lock.yaml",
    "package-lock.json",
    "yarn.lock",
    "npm-shrinkwrap.json",
    "bun.lock",
    "bun.lockb",
    "Cargo.lock",
    "Gemfile.lock",
    "poetry.lock",
    "uv.lock",
    "composer.lock",
    "go.sum",
];

/// Classifies a changed file: generated (`generated_attr` = `.gitattributes`
/// `linguist-generated`, or a known lockfile), else tests (a `tests/`, `test/` or `__tests__/`
/// directory, `*.spec.*`, `*.test.*`, `*_test.*`), else source.
pub fn classify(path: &str, generated_attr: bool) -> Class {
    let mut parts: Vec<&str> = path.split('/').collect();
    let name = parts.pop().unwrap_or_default();
    if generated_attr || LOCKFILES.contains(&name) {
        return Class::Generated;
    }
    let in_tests_dir = parts
        .iter()
        .any(|d| matches!(*d, "tests" | "test" | "__tests__"));
    let stem_marked = |marker: &str| name.contains(&format!(".{marker}."));
    if in_tests_dir || stem_marked("spec") || stem_marked("test") || name_has_test_suffix(name) {
        Class::Tests
    } else {
        Class::Source
    }
}

/// `foo_test.rs`: the part before the last dot ends in `_test`.
fn name_has_test_suffix(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(stem, _)| stem.ends_with("_test"))
}

/// The paths among `paths` with `linguist-generated` set (`set` or `true`).
pub fn generated_paths(dir: &str, paths: &[String]) -> HashSet<String> {
    let mut set = HashSet::new();
    for chunk in paths.chunks(200) {
        let mut args = vec!["check-attr", "-z", "linguist-generated", "--"];
        args.extend(chunk.iter().map(String::as_str));
        let Ok(out) = run_bytes(dir, &args) else {
            continue;
        };
        let mut tokens = out.split(|b| *b == 0);
        while let (Some(path), Some(_attr), Some(value)) =
            (tokens.next(), tokens.next(), tokens.next())
        {
            if matches!(value, b"set" | b"true") {
                set.insert(text(path));
            }
        }
    }
    set
}

/// Sets `staged`, `conflicted` and the class of every file (git reads: the index, the unmerged
/// paths and one `check-attr` for `linguist-generated`).
pub fn annotate(dir: &str, files: &mut [ChangedFile]) {
    let names = |args: &[&str]| -> HashSet<String> {
        nul_list(&run_bytes(dir, args).unwrap_or_default())
            .into_iter()
            .collect()
    };
    let staged = names(&["diff", "--cached", "--name-only", "-z"]);
    let conflicted = names(&["diff", "--name-only", "--diff-filter=U", "-z"]);
    let paths: Vec<String> = files.iter().map(|f| f.path.clone()).collect();
    let generated = generated_paths(dir, &paths);
    for f in files {
        f.staged = staged.contains(&f.path);
        f.conflicted = conflicted.contains(&f.path);
        f.class = classify(&f.path, generated.contains(&f.path));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_by_path_and_name() {
        let table = [
            ("src/app/a.ts", false, Class::Source),
            ("src-tauri/src/changes.rs", false, Class::Source),
            ("src-tauri/tests/e2e.rs", false, Class::Tests),
            ("src/__tests__/a.ts", false, Class::Tests),
            ("src/app/a.spec.ts", false, Class::Tests),
            ("src/app/a.test.tsx", false, Class::Tests),
            ("pkg/parse_test.go", false, Class::Tests),
            ("src/latest.ts", false, Class::Source),
            ("src/contest/a.ts", false, Class::Source),
            ("pnpm-lock.yaml", false, Class::Generated),
            ("src-tauri/Cargo.lock", false, Class::Generated),
            ("web/package-lock.json", false, Class::Generated),
            ("src/api.gen.ts", true, Class::Generated),
            ("tests/a.spec.ts", true, Class::Generated),
        ];
        for (path, attr, want) in table {
            assert_eq!(classify(path, attr), want, "{path}");
        }
    }
}
