//! Lexical and canonical forms of paths, shared by the worktree and task code.

use std::path::{Component, Path, PathBuf};

/// `path` without `.` and `..` components (lexically; the path need not exist).
pub(crate) fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// The canonical form of `path`. A path that does not exist (a worktree removed by hand) gets
/// the canonical form of its nearest existing ancestor with the rest appended, so it still
/// compares with canonical paths: `\\?\` on Windows, resolved symlinks such as `/var` on macOS.
pub(crate) fn canonical(path: &Path) -> PathBuf {
    if let Ok(found) = path.canonicalize() {
        return found;
    }
    let path = normalize(path);
    for ancestor in path.ancestors().skip(1) {
        if let (Ok(root), Ok(rest)) = (ancestor.canonicalize(), path.strip_prefix(ancestor)) {
            return root.join(rest);
        }
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_of_a_missing_path_keeps_the_canonical_ancestor() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("real")).unwrap();
        // A symlinked ancestor on Unix (as `/var` on macOS); on Windows the `\\?\` prefix differs.
        #[cfg(unix)]
        let task = {
            std::os::unix::fs::symlink(dir.path().join("real"), dir.path().join("link")).unwrap();
            dir.path().join("link")
        };
        #[cfg(not(unix))]
        let task = dir.path().join("real");
        let root = canonical(&task);
        let missing = task.join("lib");
        assert_eq!(canonical(&missing), root.join("lib"));
        assert!(canonical(&missing).starts_with(&root));
    }

    #[test]
    fn normalize_resolves_parent_components() {
        assert_eq!(
            normalize(Path::new("/a/app/../app-7")),
            PathBuf::from("/a/app-7")
        );
    }
}
