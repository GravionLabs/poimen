//! Source roots (#1715, ADR 0030): `sourceRoots[]` of the user config. A root is a directory that
//! holds the repositories of one GitHub owner or one Azure DevOps project: `{ path, provider, url }`.
//! Roots are per machine (never exported). The root of a directory is the longest matching path,
//! compared by path segments.

use std::ffi::OsString;
use std::path::{Component, Path};

use serde::Serialize;
use serde_json::Value;

fn home_dir() -> Option<std::path::PathBuf> {
    std::env::home_dir().filter(|h| !h.as_os_str().is_empty())
}

fn expand_home(input: &str, home: Option<&Path>) -> std::path::PathBuf {
    match (input.strip_prefix('~'), home) {
        (Some(rest), Some(h)) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            h.join(rest.trim_start_matches(['/', '\\']))
        }
        _ => std::path::PathBuf::from(input),
    }
}

/// One entry of `sourceRoots[]`; `url` is stored normalized (`https://github.com/<owner>` or
/// `https://dev.azure.com/<org>/<project>` with the project percent-encoded), `path` as written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SourceRoot {
    pub path: String,
    pub provider: String,
    pub url: String,
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(h) = s.get(i + 1..i + 3)
            && let Ok(v) = u8::from_str_radix(h, 16)
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Percent-encodes one path segment (everything but unreserved characters).
fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Host (lowercase) and decoded path segments of an https, ssh or scp-like URL.
fn split(url: &str) -> Option<(String, Vec<String>)> {
    let (authority, path) = if let Some((_, rest)) = url.split_once("://") {
        rest.split_once('/').unwrap_or((rest, ""))
    } else {
        let (host, path) = url.split_once(':')?;
        if host.contains('/') {
            return None;
        }
        (host, path)
    };
    let host = authority.rsplit('@').next()?.split(':').next()?;
    let path = path.split(['?', '#']).next().unwrap_or("");
    let seg = path
        .split('/')
        .filter(|s| !s.is_empty())
        .map(decode)
        .collect();
    Some((host.to_ascii_lowercase(), seg))
}

fn valid_owner(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn valid_name(s: &str) -> bool {
    !s.is_empty() && s != "_git" && !s.chars().any(|c| c.is_control() || c == '/' || c == '\\')
}

fn azure_url(org: &str, project: &str) -> Result<String, String> {
    if !valid_owner(org) || !valid_name(project) {
        return Err("the organization or project name is not valid".into());
    }
    Ok(format!(
        "https://dev.azure.com/{}/{}",
        encode(org),
        encode(project)
    ))
}

/// Normalizes `url` for `provider`, or says why it does not fit.
pub fn normalize_url(provider: &str, url: &str) -> Result<String, String> {
    let url = url.trim();
    let shape = match provider {
        "github" => "https://github.com/<owner>",
        "azure-devops" => "https://dev.azure.com/<org>/<project>",
        other => return Err(format!("unknown provider {other:?}")),
    };
    let bad = || format!("the url must look like {shape}");
    let (host, seg) = split(url).ok_or_else(bad)?;
    let seg: Vec<&str> = seg.iter().map(String::as_str).collect();
    if provider == "github" {
        return match (host.as_str(), seg.as_slice()) {
            ("github.com" | "ssh.github.com", [owner]) if valid_owner(owner) => {
                Ok(format!("https://github.com/{owner}"))
            }
            _ => Err(bad()),
        };
    }
    let found = match (host.as_str(), seg.as_slice()) {
        ("dev.azure.com", [org, project]) => azure_url(org, project),
        ("ssh.dev.azure.com" | "vs-ssh.visualstudio.com", ["v3", org, project]) => {
            azure_url(org, project)
        }
        (h, rest) if h.ends_with(".visualstudio.com") => {
            let org = h.trim_end_matches(".visualstudio.com");
            match rest {
                [project] | [_, project] => azure_url(org, project),
                _ => Err(bad()),
            }
        }
        _ => Err(bad()),
    };
    found.map_err(|_| bad())
}

/// Whether `path` is absolute or starts with `~` (the home).
fn absolute(path: &str) -> bool {
    match path.strip_prefix('~') {
        Some(rest) => rest.is_empty() || rest.starts_with(['/', '\\']),
        None => Path::new(path).is_absolute(),
    }
}

fn parse_entry(entry: &Value) -> Result<SourceRoot, String> {
    let obj = entry.as_object().ok_or("must be an object")?;
    let text = |key: &str| match obj.get(key) {
        Some(Value::String(s)) if !s.trim().is_empty() => Ok(s.trim().to_owned()),
        _ => Err(format!("{key} must be a non-empty string")),
    };
    let path = text("path")?;
    let provider = text("provider")?;
    let url = normalize_url(&provider, &text("url")?)?;
    if !absolute(&path) {
        return Err(format!("path {path:?} must be absolute or start with ~"));
    }
    Ok(SourceRoot {
        path,
        provider,
        url,
    })
}

/// Segments of `path` for matching: `~` resolved against `home`, no `.` and no empty part, lowercase
/// on a case-insensitive file system.
fn segments(path: &str, home: Option<&Path>, fold: bool) -> Vec<OsString> {
    let expanded = expand_home(path, home);
    expanded
        .components()
        .filter(|c| !matches!(c, Component::CurDir))
        .map(|c| {
            let s = c.as_os_str();
            if fold {
                OsString::from(s.to_string_lossy().to_lowercase())
            } else {
                s.to_owned()
            }
        })
        .collect()
}

/// Whether the file system of this platform ignores case (Windows, macOS).
const fn folds_case() -> bool {
    cfg!(any(windows, target_os = "macos"))
}

/// The roots of `sourceRoots[]`; an entry that is invalid or repeats a path is a warning and is
/// left out, the rest loads.
pub fn parse(value: &Value, warnings: &mut Vec<String>) -> Vec<SourceRoot> {
    parse_with(value, warnings, home_dir().as_deref(), folds_case())
}

fn parse_with(
    value: &Value,
    warnings: &mut Vec<String>,
    home: Option<&Path>,
    fold: bool,
) -> Vec<SourceRoot> {
    let Some(entries) = value.as_array() else {
        warnings.push("sourceRoots must be a list; no source roots".into());
        return Vec::new();
    };
    let mut out: Vec<SourceRoot> = Vec::new();
    for (i, entry) in entries.iter().enumerate() {
        match parse_entry(entry) {
            Ok(r)
                if out
                    .iter()
                    .any(|o| segments(&o.path, home, fold) == segments(&r.path, home, fold)) =>
            {
                warnings.push(format!(
                    "sourceRoots[{i}]: the path {:?} is already a root; ignored",
                    r.path
                ));
            }
            Ok(r) => out.push(r),
            Err(e) => warnings.push(format!("sourceRoots[{i}]: {e}; ignored")),
        }
    }
    out
}

/// The roots of `~/.config/poimen/config.json` under `home` (the server reads them itself, so a
/// machine lists and clones its own roots); a missing or invalid file or entry gives none.
pub fn user_roots(home: Option<&Path>) -> Vec<SourceRoot> {
    let config = home
        .and_then(|h| std::fs::read_to_string(crate::settings::config_path(h)).ok())
        .and_then(|t| crate::jsonc::from_str::<Value>(&t).ok());
    match config.as_ref().and_then(|c| c.get("sourceRoots")) {
        Some(v) => parse_with(v, &mut Vec::new(), home, folds_case()),
        None => Vec::new(),
    }
}

/// The directory of `root`, `~` resolved against `home`.
pub fn root_dir(root: &SourceRoot, home: Option<&Path>) -> std::path::PathBuf {
    expand_home(&root.path, home)
}

/// The root whose path is `path` (as written or resolved), by path segments.
pub fn root_at<'a>(
    path: &str,
    roots: &'a [SourceRoot],
    home: Option<&Path>,
) -> Option<&'a SourceRoot> {
    let fold = folds_case();
    let want = segments(path, home, fold);
    roots.iter().find(|r| segments(&r.path, home, fold) == want)
}

/// The root of `dir`: the longest root whose path is `dir` or a parent of it, by path segments.
pub fn root_of<'a>(dir: &Path, roots: &'a [SourceRoot]) -> Option<&'a SourceRoot> {
    root_of_with(dir, roots, home_dir().as_deref(), folds_case())
}

fn root_of_with<'a>(
    dir: &Path,
    roots: &'a [SourceRoot],
    home: Option<&Path>,
    fold: bool,
) -> Option<&'a SourceRoot> {
    let dir = segments(&dir.to_string_lossy(), home, fold);
    roots
        .iter()
        .map(|r| (segments(&r.path, home, fold), r))
        .filter(|(seg, _)| !seg.is_empty() && dir.starts_with(seg))
        .max_by_key(|(seg, _)| seg.len())
        .map(|(_, r)| r)
}

/// Returns `text` with `sourceRoots` replaced by `roots` after validating every entry; the stored
/// entries carry the normalized URL. Other keys and comments stay.
pub fn set_text(text: &str, roots: &Value) -> Result<String, String> {
    let mut warnings = Vec::new();
    let parsed = parse(roots, &mut warnings);
    if warnings.is_empty() && parsed.len() != roots.as_array().map_or(0, Vec::len) {
        warnings.push("a root was not accepted".into());
    }
    if !warnings.is_empty() {
        return Err(format!("sourceRoots: {}", warnings.join("; ")));
    }
    let value = serde_json::to_string(&parsed).map_err(|e| e.to_string())?;
    crate::settings::set_key_text(text, "sourceRoots", &value)
}

#[cfg(test)]
#[path = "source_roots_tests.rs"]
mod tests;
