//! The `cwd` of `start_agent` (#1771): a directory inside the target space, so a space on a root
//! folder can start agents in the repositories below it. It never widens what the space allows.

use std::path::Path;

use super::Fail;

/// The canonical form of `cwd` when it is an existing directory inside `space_dir`. Both sides
/// are canonicalized, so `..` and symlinks cannot leave the space; the comparison is per path
/// component, so `/work2` is not inside `/work`.
pub(super) fn inside(cwd: &str, space_dir: &str) -> Result<String, Fail> {
    let path = Path::new(cwd);
    if !path.is_absolute() {
        return Err(Fail::Tool("`cwd` must be an absolute path".into()));
    }
    let dir = path
        .canonicalize()
        .ok()
        .filter(|p| p.is_dir())
        .ok_or_else(|| Fail::Tool(format!("`cwd` {cwd} is not an existing directory")))?;
    let root = Path::new(space_dir).canonicalize().map_err(|_| {
        Fail::Tool(format!(
            "the directory {space_dir} of the space cannot be read"
        ))
    })?;
    if !dir.starts_with(&root) {
        return Err(Fail::Tool(format!(
            "refused: `cwd` {cwd} is outside the directory {space_dir} of the space; start the \
             agent in the space of that directory instead"
        )));
    }
    Ok(dir.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(r: Result<String, Fail>) -> String {
        match r {
            Err(Fail::Tool(m)) => m,
            Ok(dir) => panic!("expected a tool error, got {dir}"),
            Err(_) => panic!("expected a tool error"),
        }
    }

    fn taken(r: Result<String, Fail>) -> String {
        match r {
            Ok(dir) => dir,
            Err(Fail::Tool(m)) => panic!("refused: {m}"),
            Err(_) => panic!("failed"),
        }
    }

    #[test]
    fn a_directory_below_the_space_is_taken_and_one_outside_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("space/poimen/src")).unwrap();
        std::fs::create_dir_all(root.join("space2")).unwrap();
        let space = root.join("space").display().to_string();
        let sub = root.join("space/poimen").display().to_string();

        assert_eq!(taken(inside(&sub, &space)), sub);
        assert_eq!(taken(inside(&space, &space)), space);
        // Built from the path as given, not the canonical one: on Windows that is a verbatim
        // `\\?\` path, in which `..` is a name and not a step up.
        let up = tmp
            .path()
            .join("space")
            .join("poimen")
            .join("..")
            .join("..");
        let up = up.display().to_string();
        assert!(refused(inside(&up, &space)).starts_with("refused:"));
        let sibling = root.join("space2").display().to_string();
        assert!(refused(inside(&sibling, &space)).starts_with("refused:"));
        assert!(refused(inside("poimen", &space)).contains("absolute"));
        let missing = root.join("space/nope").display().to_string();
        assert!(refused(inside(&missing, &space)).contains("not an existing directory"));
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_out_of_the_space_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("space")).unwrap();
        std::fs::create_dir_all(root.join("elsewhere")).unwrap();
        std::os::unix::fs::symlink(root.join("elsewhere"), root.join("space/link")).unwrap();
        let space = root.join("space").display().to_string();
        let link = root.join("space/link").display().to_string();
        assert!(refused(inside(&link, &space)).starts_with("refused:"));
    }
}
