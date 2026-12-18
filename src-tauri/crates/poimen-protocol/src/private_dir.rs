//! The owner and the mode of the directories poimen keeps its socket in.

/// The effective user id of this process, read as the owner of a file created now (std has no
/// safe uid getter and this crate forbids `unsafe`).
#[cfg(unix)]
pub fn current_uid() -> std::io::Result<u32> {
    use std::os::unix::fs::MetadataExt;
    use std::sync::atomic::{AtomicU64, Ordering};
    // Threads of one process may probe within the same clock tick (macOS: microseconds).
    static PROBE: AtomicU64 = AtomicU64::new(0);
    let probe = std::env::temp_dir().join(format!(
        "poimen-uid-{}-{}-{}",
        std::process::id(),
        PROBE.fetch_add(1, Ordering::Relaxed),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)?;
    let uid = file.metadata().map(|m| m.uid());
    drop(file);
    let _ = std::fs::remove_file(&probe);
    uid
}

/// Checks that `dir` is a real directory (not a symlink) owned by the current user with no
/// group/other permission bits. With `fix`, a directory we own but with loose bits is chmod 0700;
/// a symlink, a foreign owner or loose bits without `fix` give `PermissionDenied`. A missing
/// directory is `NotFound`.
#[cfg(unix)]
pub fn check_private_dir(dir: &std::path::Path, fix: bool) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    let deny = |why: &str| {
        Error::new(
            ErrorKind::PermissionDenied,
            format!("{} {why}", dir.display()),
        )
    };
    let meta = std::fs::symlink_metadata(dir)?;
    if !meta.file_type().is_dir() {
        return Err(deny("is not a real directory"));
    }
    if meta.uid() != current_uid()? {
        return Err(deny("is owned by another user"));
    }
    if meta.mode() & 0o077 != 0 {
        if !fix {
            return Err(deny("is accessible by group or others"));
        }
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}
