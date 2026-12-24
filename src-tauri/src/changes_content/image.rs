//! The image side of `changes_file` (#1332): the old and the new bytes of a changed PNG, JPEG,
//! GIF or WebP file, told and capped like the images of the file preview (`file_preview`). SVG is
//! text and keeps its line diff, with its comments and findings.

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Serialize;
use std::path::Path;

use crate::changes::{ChangedFile, Status};
use crate::changes_content::FileContent;
use crate::file_preview::{
    IMAGE_SNIFF_BYTES, MAX_IMAGE_BYTES, has_magic, image_extension, read_up_to,
};
use crate::git::run_bytes;

/// One version of a changed image; `data` is the file in base64.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImageSide {
    pub mime: &'static str,
    pub data: String,
    pub size: u64,
}

/// Where the bytes of one side are.
enum Source {
    /// A blob, as `<revision>:<path>`.
    Blob(String),
    /// A file of the working tree.
    File(std::path::PathBuf),
}

/// One side before its content is read.
struct Found {
    mime: &'static str,
    source: Source,
    size: u64,
}

/// The raster image type of the extension of `path`.
fn raster(path: &str) -> Option<&'static str> {
    image_extension(Path::new(path)).filter(|mime| *mime != "image/svg+xml")
}

fn old_side(dir: &str, from: &str, path: &str) -> Result<Option<Found>, String> {
    let Some(mime) = raster(path) else {
        return Ok(None);
    };
    let blob = format!("{from}:{path}");
    let size = run_bytes(dir, &["cat-file", "-s", &blob])?;
    let size = String::from_utf8_lossy(&size)
        .trim()
        .parse()
        .map_err(|_| format!("the size of {path} could not be read"))?;
    Ok(Some(Found {
        mime,
        source: Source::Blob(blob),
        size,
    }))
}

/// `None` for a symlink too: its content is the target path, never what the link points at.
fn new_side(dir: &str, path: &str) -> Option<Found> {
    let mime = raster(path)?;
    let full = Path::new(dir).join(path);
    let meta = std::fs::symlink_metadata(&full).ok()?;
    meta.is_file().then_some(Found {
        mime,
        source: Source::File(full),
        size: meta.len(),
    })
}

/// The bytes of a side; `None` when they are not the image its extension names.
fn load(dir: &str, found: &Found) -> Result<Option<Vec<u8>>, String> {
    let bytes = match &found.source {
        Source::Blob(blob) => run_bytes(dir, &["cat-file", "blob", blob])?,
        // One byte over the cap shows a file that grew since its size was read.
        Source::File(path) => read_up_to(path, MAX_IMAGE_BYTES + 1)?,
    };
    let head = &bytes[..bytes.len().min(IMAGE_SNIFF_BYTES as usize)];
    Ok(has_magic(found.mime, head).then_some(bytes))
}

/// The old and new image of the changed `file`; `None` when it is not an image on every side it
/// has, so the rules for any other file apply. The sizes are checked before content is read.
pub(crate) fn read(
    dir: &str,
    from: &str,
    file: &ChangedFile,
) -> Result<Option<FileContent>, String> {
    let has_old = !matches!(file.status, Status::Added | Status::Untracked);
    let has_new = file.status != Status::Deleted;
    let old_path = file.old_path.as_deref().unwrap_or(&file.path);
    if (has_old && raster(old_path).is_none()) || (has_new && raster(&file.path).is_none()) {
        return Ok(None);
    }
    let old = if has_old {
        old_side(dir, from, old_path)?
    } else {
        None
    };
    let new = if has_new {
        match new_side(dir, &file.path) {
            Some(found) => Some(found),
            None => return Ok(None),
        }
    } else {
        None
    };
    let too_large = |size| FileContent::ImageTooLarge {
        size,
        limit: MAX_IMAGE_BYTES,
    };
    if let Some(side) = [&old, &new]
        .into_iter()
        .flatten()
        .find(|s| s.size > MAX_IMAGE_BYTES)
    {
        return Ok(Some(too_large(side.size)));
    }
    let mut sides = [None, None];
    for (side, found) in sides.iter_mut().zip([old, new]) {
        let Some(found) = found else { continue };
        let Some(bytes) = load(dir, &found)? else {
            return Ok(None);
        };
        let size = bytes.len() as u64;
        if size > MAX_IMAGE_BYTES {
            return Ok(Some(too_large(size)));
        }
        *side = Some(ImageSide {
            mime: found.mime,
            data: STANDARD.encode(&bytes),
            size,
        });
    }
    let [old, new] = sides;
    Ok(Some(FileContent::Image { old, new }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::changes::{Scope, file};
    use crate::test_dir::TestDir;

    const OLD: &[u8] = b"\x89PNG\r\n\x1a\n\0old";
    const NEW: &[u8] = b"\x89PNG\r\n\x1a\n\0newer";

    fn git(dir: &Path, args: &[&str]) {
        let out = crate::test_env::command("git", dir)
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// A repository on `feat/x`, branched from `origin/release/next`, which holds `logo.png` and
    /// `gone.png` with [`OLD`].
    fn repo() -> TestDir {
        let dir = TestDir::new("poimen-changes-image-");
        git(&dir, &["init", "-b", "main"]);
        std::fs::write(dir.join("logo.png"), OLD).unwrap();
        std::fs::write(dir.join("gone.png"), OLD).unwrap();
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-m", "init"]);
        git(
            &dir,
            &["update-ref", "refs/remotes/origin/release/next", "HEAD"],
        );
        git(&dir, &["checkout", "-b", "feat/x"]);
        dir
    }

    fn content(dir: &Path, scope: Scope, path: &str) -> FileContent {
        file(&dir.to_string_lossy(), scope, None, path, false, None).unwrap()
    }

    fn png(data: &str, size: u64) -> Option<ImageSide> {
        Some(ImageSide {
            mime: "image/png",
            data: data.into(),
            size,
        })
    }

    // OLD and NEW in base64.
    fn old() -> Option<ImageSide> {
        png("iVBORw0KGgoAb2xk", 12)
    }
    fn new() -> Option<ImageSide> {
        png("iVBORw0KGgoAbmV3ZXI=", 14)
    }

    #[test]
    fn the_uncommitted_scope_compares_the_working_tree_with_head() {
        let dir = repo();
        // A commit on the branch moves `HEAD` away from the base.
        std::fs::write(dir.join("logo.png"), NEW).unwrap();
        git(&dir, &["commit", "-am", "newer logo"]);
        std::fs::write(dir.join("logo.png"), OLD).unwrap();
        assert_eq!(
            content(&dir, Scope::Uncommitted, "logo.png"),
            FileContent::Image {
                old: new(),
                new: old()
            }
        );
    }

    #[test]
    fn the_base_scope_compares_the_working_tree_with_the_merge_base() {
        let dir = repo();
        std::fs::write(dir.join("logo.png"), b"\x89PNG\r\n\x1a\n\0between").unwrap();
        git(&dir, &["commit", "-am", "between"]);
        std::fs::write(dir.join("logo.png"), NEW).unwrap();
        assert_eq!(
            content(&dir, Scope::Base, "logo.png"),
            FileContent::Image {
                old: old(),
                new: new()
            }
        );
    }

    #[test]
    fn an_added_or_deleted_image_has_one_side_in_each_scope() {
        let dir = repo();
        std::fs::write(dir.join("loose.png"), NEW).unwrap();
        std::fs::write(dir.join("staged.png"), NEW).unwrap();
        git(&dir, &["add", "staged.png"]);
        for scope in [Scope::Base, Scope::Uncommitted] {
            for path in ["loose.png", "staged.png"] {
                assert_eq!(
                    content(&dir, scope, path),
                    FileContent::Image {
                        old: None,
                        new: new()
                    },
                    "{scope:?} {path}"
                );
            }
        }
        // Unstaged first: next to a deleted file git would tell a rename.
        git(&dir, &["rm", "--cached", "staged.png"]);
        std::fs::remove_file(dir.join("staged.png")).unwrap();
        std::fs::remove_file(dir.join("loose.png")).unwrap();
        std::fs::remove_file(dir.join("gone.png")).unwrap();
        for scope in [Scope::Base, Scope::Uncommitted] {
            assert_eq!(
                content(&dir, scope, "gone.png"),
                FileContent::Image {
                    old: old(),
                    new: None
                },
                "{scope:?}"
            );
        }
    }

    #[test]
    fn a_renamed_image_reads_the_old_path() {
        let dir = repo();
        git(&dir, &["mv", "logo.png", "brand.png"]);
        for scope in [Scope::Base, Scope::Uncommitted] {
            assert_eq!(
                content(&dir, scope, "brand.png"),
                FileContent::Image {
                    old: old(),
                    new: old()
                },
                "{scope:?}"
            );
        }
    }

    #[test]
    fn the_cap_is_that_of_the_preview_on_either_side() {
        let dir = repo();
        let mut bytes = OLD.to_vec();
        // Above the text limits, at the image cap: still sent.
        bytes.resize(MAX_IMAGE_BYTES as usize, 0);
        std::fs::write(dir.join("logo.png"), &bytes).unwrap();
        assert!(matches!(
            content(&dir, Scope::Base, "logo.png"),
            FileContent::Image { new: Some(side), .. } if side.size == MAX_IMAGE_BYTES
        ));
        bytes.push(0);
        std::fs::write(dir.join("logo.png"), &bytes).unwrap();
        let too_large = FileContent::ImageTooLarge {
            size: MAX_IMAGE_BYTES + 1,
            limit: MAX_IMAGE_BYTES,
        };
        assert_eq!(content(&dir, Scope::Base, "logo.png"), too_large);
        git(&dir, &["commit", "-am", "huge"]);
        std::fs::write(dir.join("logo.png"), NEW).unwrap();
        assert_eq!(content(&dir, Scope::Uncommitted, "logo.png"), too_large);
    }

    #[test]
    fn a_file_that_is_not_the_image_its_name_says_follows_the_other_rules() {
        let dir = repo();
        std::fs::write(dir.join("logo.png"), b"\0not a png").unwrap();
        std::fs::write(dir.join("notes.png"), "text\n").unwrap();
        std::fs::write(dir.join("icon.svg"), "<svg></svg>\n").unwrap();
        std::fs::write(dir.join("data.bin"), NEW).unwrap();
        let text = |new: &str| FileContent::Text {
            old: String::new(),
            new: new.into(),
        };
        let at = |path| content(&dir, Scope::Uncommitted, path);
        assert_eq!(at("logo.png"), FileContent::Binary);
        assert_eq!(at("notes.png"), text("text\n"));
        assert_eq!(at("icon.svg"), text("<svg></svg>\n"));
        assert_eq!(at("data.bin"), FileContent::Binary);
    }

    #[test]
    #[cfg(unix)] // symlinks need privileges on Windows
    fn a_symlink_with_an_image_name_is_not_followed() {
        let dir = repo();
        std::os::unix::fs::symlink("gone.png", dir.join("link.png")).unwrap();
        assert_eq!(
            content(&dir, Scope::Uncommitted, "link.png"),
            FileContent::Text {
                old: String::new(),
                new: "gone.png".into()
            }
        );
    }
}
