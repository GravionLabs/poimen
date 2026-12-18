//! `srt`, the engine of the agent sandbox (ADR 0044): where it is, and how it gets there. No
//! package holds it; the release publishes `srt-<platform>.tar.gz` and [`setup`] downloads the one
//! of the running poimen version into the data directory.
//!
//! [`lookup`] is the only way to find an `srt`: the download of the pinned version, else an `srt`
//! on `PATH` that reports this version. The server calls [`find`].

use std::ffi::OsString;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use poimen_protocol::{CHANNEL, Channel};

use crate::gui_path;
use crate::release_download::{Fetch, RELEASES, expected_sum, sha256_hex};

/// The version the release ships and the only one poimen uses.
pub const PINNED_VERSION: &str = env!("POIMEN_SRT_VERSION");

/// How long `srt --version` may take (an `srt` from npm starts `node`).
const VERSION_LIMIT: Duration = Duration::from_secs(10);

/// An install directory this old was left by a killed setup: no running one takes that long.
const STALE_INSTALL: Duration = Duration::from_secs(24 * 60 * 60);

/// Where a usable `srt` comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    DataDir,
    Path,
}

/// A usable `srt` of [`PINNED_VERSION`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Srt {
    pub path: PathBuf,
    pub source: Source,
}

/// Why there is no usable `srt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Missing {
    /// Windows: no sandbox.
    Unsupported,
    NotFound,
    WrongVersion {
        path: PathBuf,
        found: String,
    },
    /// Also a glibc binary on a musl system, which the system reports as a missing file.
    DoesNotRun {
        path: PathBuf,
        why: String,
    },
}

impl Missing {
    /// The reason; with `paths` false no directory is named (also not by the program's output).
    pub fn reason(&self, paths: bool) -> String {
        let at = |path: &Path| match paths {
            true => format!(" {}", path.display()),
            false => String::new(),
        };
        match self {
            Missing::Unsupported => "the sandbox is not available on this system".into(),
            Missing::NotFound => "not found".into(),
            Missing::WrongVersion { path, found } => {
                let found = match paths {
                    true => found.as_str(),
                    // Only something that looks like a version: the output could name anything.
                    false if found.chars().all(|c| c.is_ascii_digit() || c == '.') => found,
                    false => "unknown",
                };
                format!("srt{} is version {found}, not {PINNED_VERSION}", at(path))
            }
            Missing::DoesNotRun { path, why } => match why.lines().find(|l| !l.trim().is_empty()) {
                Some(line) if paths => format!("srt{} does not run: {}", at(path), line.trim()),
                _ => format!("srt{} does not run", at(path)),
            },
        }
    }
}

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.reason(true))
    }
}

/// Runs `<program> --version` and returns its stdout, or why it failed.
pub type VersionOf<'a> = dyn Fn(&Path) -> Result<String, String> + 'a;

/// The `<platform>` of `srt-<platform>.tar.gz` for [`std::env::consts`] `OS` and `ARCH`.
pub fn platform(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("linux", "x86_64") => Some("linux-x64"),
        ("linux", "aarch64") => Some("linux-arm64"),
        ("macos", "x86_64") => Some("macos-x64"),
        ("macos", "aarch64") => Some("macos-arm64"),
        _ => None,
    }
}

/// `$XDG_DATA_HOME/poimen`, else `~/.local/share/poimen` (`poimen-rc` on rc). A relative
/// `XDG_DATA_HOME` is ignored (XDG base directory specification).
pub fn data_dir_from(
    xdg_data: Option<OsString>,
    home: Option<OsString>,
    channel: Channel,
) -> Option<PathBuf> {
    let absolute = |v: Option<OsString>| v.map(PathBuf::from).filter(|p| p.is_absolute());
    absolute(xdg_data)
        .or_else(|| absolute(home).map(|h| h.join(".local").join("share")))
        .map(|base| base.join(channel.named("poimen")))
}

/// [`data_dir_from`] of this process.
pub fn data_dir() -> Option<PathBuf> {
    data_dir_from(
        std::env::var_os("XDG_DATA_HOME"),
        std::env::var_os("HOME"),
        CHANNEL,
    )
}

/// The real [`VersionOf`]: in `/`, so no file of a worktree plays a part, with `search_path` for
/// an `srt` from npm, which starts `node`.
pub fn run_version(program: &Path, search_path: &str) -> Result<String, String> {
    run_version_within(program, search_path, VERSION_LIMIT)
}

/// [`run_version`] that kills a program still running after `limit`.
fn run_version_within(
    program: &Path,
    search_path: &str,
    limit: Duration,
) -> Result<String, String> {
    let mut child = gui_path::command(program)
        .arg("--version")
        .env("PATH", search_path)
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let stdout = read_in_thread(child.stdout.take());
    let stderr = read_in_thread(child.stderr.take());
    // The pipes close when the program ends, so they are what is waited on.
    let deadline = Instant::now() + limit;
    let left = || deadline.saturating_duration_since(Instant::now());
    let out = stdout.recv_timeout(left());
    let err = stderr.recv_timeout(left());
    let (Ok(out), Ok(err)) = (out, err) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("`--version` did not finish in time".into());
    };
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() {
        let why = String::from_utf8_lossy(&err).trim().to_owned();
        return Err(format!("{status}: {why}"));
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

fn read_in_thread(pipe: Option<impl io::Read + Send + 'static>) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        let _ = tx.send(bytes);
    });
    rx
}

fn check(path: PathBuf, source: Source, version_of: &VersionOf<'_>) -> Result<Srt, Missing> {
    match version_of(&path) {
        Err(why) => Err(Missing::DoesNotRun { path, why }),
        Ok(out) if out.trim() == PINNED_VERSION => Ok(Srt { path, source }),
        Ok(out) => Err(Missing::WrongVersion {
            path,
            found: out.trim().to_owned(),
        }),
    }
}

/// `<data_dir>/srt/<pinned version>/srt`, else the first `srt` on `search_path` that reports the
/// pinned version. When neither is usable, the reason is the download's if there is one.
pub fn lookup(
    os: &str,
    data_dir: Option<&Path>,
    search_path: &str,
    version_of: &VersionOf<'_>,
) -> Result<Srt, Missing> {
    if os == "windows" {
        return Err(Missing::Unsupported);
    }
    let downloaded = data_dir
        .map(|d| d.join("srt").join(PINNED_VERSION).join("srt"))
        .filter(|p| p.is_file())
        .map(|p| check(p, Source::DataDir, version_of));
    if let Some(Ok(srt)) = downloaded {
        return Ok(srt);
    }
    let mut refused = downloaded.and_then(Result::err);
    // A relative entry would resolve inside whatever directory the caller is in.
    for dir in std::env::split_paths(search_path).filter(|d| d.is_absolute()) {
        let program = dir.join("srt");
        if !program.is_file() {
            continue;
        }
        match check(program, Source::Path, version_of) {
            Ok(srt) => return Ok(srt),
            Err(why) => {
                refused.get_or_insert(why);
            }
        }
    }
    Err(refused.unwrap_or(Missing::NotFound))
}

/// [`lookup`] on this machine: what the server wraps agents with.
pub fn find() -> Result<Srt, Missing> {
    let path = gui_path::child_path();
    lookup(
        std::env::consts::OS,
        data_dir().as_deref(),
        &path,
        &|program| run_version(program, &path),
    )
}

/// What [`setup`] works with.
pub struct Setup<'a> {
    /// [`std::env::consts::OS`].
    pub os: &'a str,
    /// [`std::env::consts::ARCH`].
    pub arch: &'a str,
    pub data_dir: Option<&'a Path>,
    pub search_path: &'a str,
    /// The version of the running poimen: its release carries the asset.
    pub release: &'a str,
    pub fetch: &'a dyn Fetch,
    pub version_of: &'a VersionOf<'a>,
}

/// What [`setup`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// A usable `srt` was there; nothing was downloaded.
    Present(Srt),
    Installed {
        path: PathBuf,
        /// The other versions removed from the data directory.
        removed: Vec<String>,
    },
}

/// The asset of `platform` from the release `release`, checked against its `SHA256SUMS`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    pub asset: String,
    pub url: String,
    pub sha256: String,
    pub bytes: Vec<u8>,
}

/// The only download of `srt`: [`setup`] installs it here, the app copies it to a remote machine.
pub fn download(fetch: &dyn Fetch, release: &str, platform: &str) -> Result<Download, String> {
    if release.contains("-beta") {
        return Err(format!(
            "poimen {release} is a beta build without a release, so there is no srt to download; \
             install version {PINNED_VERSION} of @anthropic-ai/sandbox-runtime with npm"
        ));
    }
    let asset = format!("srt-{platform}.tar.gz");
    let base = format!("{RELEASES}/v{release}");
    let sums = fetch.get(&format!("{base}/SHA256SUMS"))?;
    let expected = expected_sum(&String::from_utf8_lossy(&sums), &asset)
        .ok_or_else(|| format!("SHA256SUMS of v{release} lists no {asset}"))?;
    let url = format!("{base}/{asset}");
    let bytes = fetch.get(&url)?;
    let sha256 = sha256_hex(&bytes);
    if sha256 != expected {
        return Err(format!(
            "{asset} does not match SHA256SUMS (expected {expected}, got {sha256})"
        ));
    }
    Ok(Download {
        asset,
        url,
        sha256,
        bytes,
    })
}

/// Uses the `srt` [`lookup`] finds, else downloads the asset of the running release, checks it
/// against `SHA256SUMS` and only then unpacks and installs it. A failure leaves nothing behind.
pub fn setup(s: &Setup<'_>) -> Result<Outcome, String> {
    let unavailable = || {
        format!(
            "the sandbox is not available on {} ({}): there is no srt for it",
            s.os, s.arch
        )
    };
    match lookup(s.os, s.data_dir, s.search_path, s.version_of) {
        Ok(srt) => return Ok(Outcome::Present(srt)),
        Err(Missing::Unsupported) => return Err(unavailable()),
        Err(_) => {}
    }
    let platform = platform(s.os, s.arch).ok_or_else(unavailable)?;
    let data_dir = s
        .data_dir
        .ok_or("there is no data directory: HOME is not set")?;
    let archive = download(s.fetch, s.release, platform)
        .map_err(|why| format!("{why}; nothing was installed"))?
        .bytes;

    let root = data_dir.join("srt");
    let installed = install(s, &root, &archive);
    if installed.is_err() {
        // Only succeeds when nothing is in it.
        let _ = std::fs::remove_dir(&root);
    }
    let path = installed?;
    Ok(Outcome::Installed {
        path,
        removed: remove_other_versions(&root),
    })
}

/// Unpacks the checked `archive` beside the target and renames it into place once it ran.
fn install(s: &Setup<'_>, root: &Path, archive: &[u8]) -> Result<PathBuf, String> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let stage = root.join(format!(".install-{}-{nanos}", std::process::id()));
    let failed = |what: &str, e: io::Error| format!("cannot {what} below {}: {e}", root.display());
    std::fs::create_dir_all(root).map_err(|e| failed("create the directory", e))?;
    remove_stale_installs(root, nanos);
    std::fs::create_dir(&stage).map_err(|e| failed("create a temporary directory", e))?;
    let result = stage_and_move(s, root, &stage, archive);
    // Best effort: what is left is a hidden directory that no lookup reads.
    let _ = std::fs::remove_dir_all(&stage);
    result
}

/// Removes the `.install-<pid>-<nanos>` directories that killed setups left in `root`.
fn remove_stale_installs(root: &Path, now_nanos: u128) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let started = name
            .strip_prefix(".install-")
            .and_then(|rest| rest.split_once('-'))
            .and_then(|(_, nanos)| nanos.parse::<u128>().ok());
        if started.is_some_and(|at| now_nanos.saturating_sub(at) > STALE_INSTALL.as_nanos()) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn stage_and_move(
    s: &Setup<'_>,
    root: &Path,
    stage: &Path,
    archive: &[u8],
) -> Result<PathBuf, String> {
    let file = stage.join("srt.tar.gz");
    let unpacked = stage.join("unpacked");
    let failed = |what: &str, e: io::Error| format!("cannot {what}: {e}");
    std::fs::write(&file, archive).map_err(|e| failed("write the archive", e))?;
    std::fs::create_dir(&unpacked).map_err(|e| failed("create the unpack directory", e))?;
    let path = gui_path::absolute_entries(s.search_path);
    let tar = gui_path::resolve_program("tar", &path).ok_or("tar is not on the PATH")?;
    let out = gui_path::command(&tar)
        .arg("-xzf")
        .arg(&file)
        .arg("-C")
        .arg(&unpacked)
        .env("PATH", &path)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| failed("run tar", e))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(format!("cannot unpack the archive: {why}"));
    }

    let program = unpacked.join("srt");
    if !std::fs::symlink_metadata(&program).is_ok_and(|m| m.is_file()) {
        return Err("the archive holds no srt".into());
    }
    #[cfg(unix)]
    std::fs::set_permissions(
        &program,
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )
    .map_err(|e| failed("make srt executable", e))?;
    check(program, Source::DataDir, s.version_of).map_err(|why| {
        format!(
            "the downloaded {}; nothing was installed (the Linux builds need glibc)",
            why.reason(true)
        )
    })?;

    let target = root.join(PINNED_VERSION);
    let old = stage.join("old");
    // A directory that the lookup refused: moved aside, removed with the stage.
    let had_old = std::fs::rename(&target, &old).is_ok();
    if let Err(e) = std::fs::rename(&unpacked, &target) {
        if had_old {
            let _ = std::fs::rename(&old, &target);
        }
        return Err(failed("move srt into place", e));
    }
    Ok(target.join("srt"))
}

/// Removes every entry of `root` but the pinned version; hidden ones belong to a running install.
/// Returns what was removed; an entry that cannot be removed stays for the next install.
fn remove_other_versions(root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut removed: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == PINNED_VERSION || name.starts_with('.') {
                return None;
            }
            let done = match entry.file_type() {
                Ok(t) if t.is_dir() => std::fs::remove_dir_all(entry.path()),
                _ => std::fs::remove_file(entry.path()),
            };
            done.is_ok().then_some(name)
        })
        .collect();
    removed.sort();
    removed
}

#[cfg(test)]
mod tests;
