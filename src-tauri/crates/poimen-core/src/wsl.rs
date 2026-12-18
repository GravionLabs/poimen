//! What a sandbox hides of Windows when poimen runs in WSL (ADR 0044): the Windows drives,
//! wherever they are mounted, the interop sockets and handler, and the interop variable.
//!
//! The sandbox profiles build their deny list here and `poimen doctor` checks the same list.
//! What is read of the system comes through a [`ReadFile`] and a [`Var`], so tests use fakes.

use std::path::{Path, PathBuf};

/// Reads a file of the system, `None` when it is not there.
pub type ReadFile<'a> = dyn Fn(&Path) -> Option<String> + 'a;
/// A variable of the environment.
pub type Var<'a> = dyn Fn(&str) -> Option<String> + 'a;

/// Where WSL mounts the Windows drives by default (`[automount] root`).
pub const DRIVES: &str = "/mnt";
/// The interop sockets (`/run/WSL`) and the interop handler (`/init`): without the `F` flag of
/// `binfmt_misc` the kernel opens the handler in the caller's mount namespace.
pub const HIDDEN_RUNTIME: [&str; 2] = ["/run/WSL", "/init"];
/// The interop socket of a shell; unset, a Windows program finds no way out.
pub const HIDDEN_VAR: &str = "WSL_INTEROP";

const OS_RELEASE: &str = "/proc/sys/kernel/osrelease";
const MOUNTS: &str = "/proc/self/mounts";
/// The handler that starts Windows programs; newer WSL versions register the `-late` one.
const INTEROP: [&str; 2] = [
    "/proc/sys/fs/binfmt_misc/WSLInterop",
    "/proc/sys/fs/binfmt_misc/WSLInterop-late",
];

/// Whether this Linux runs in WSL: the kernel names Microsoft in its release, the interop handler
/// is registered, or the shell names its distribution. Each alone is enough, since a server of a
/// systemd unit has no `WSL_DISTRO_NAME` and switched-off interop may register no handler.
pub fn is_wsl(read: &ReadFile<'_>, var: &Var<'_>) -> bool {
    let release =
        read(Path::new(OS_RELEASE)).is_some_and(|r| r.to_lowercase().contains("microsoft"));
    let interop = INTEROP.iter().any(|p| read(Path::new(p)).is_some());
    let distro = var("WSL_DISTRO_NAME").is_some_and(|name| !name.is_empty());
    release || interop || distro
}

/// Where Windows drives are mounted, from `/proc/self/mounts`: `drvfs` (WSL 1, and a
/// `mount -t drvfs` by hand) or `9p` with `aname=drvfs` (WSL 2). A mount inside one already
/// listed is left out.
pub fn windows_mounts(read: &ReadFile<'_>) -> Vec<PathBuf> {
    let mut mounts: Vec<PathBuf> = Vec::new();
    let text = read(Path::new(MOUNTS)).unwrap_or_default();
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [_, point, kind, options, ..] = fields[..] else {
            continue;
        };
        let drvfs = kind == "drvfs"
            || (kind == "9p" && options.split(',').any(|o| o.starts_with("aname=drvfs")));
        if drvfs {
            // `/proc/self/mounts` escapes a space as `\040`.
            add(&mut mounts, PathBuf::from(point.replace("\\040", " ")));
        }
    }
    mounts
}

/// What a sandbox hides of Windows on this machine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hidden {
    /// The directories and files no sandboxed process reads or writes.
    pub paths: Vec<PathBuf>,
    /// The variable to unset inside the sandbox, `None` outside WSL.
    pub var: Option<&'static str>,
}

impl Hidden {
    /// The hidden path `path` lies under, if any.
    pub fn holding(&self, path: &Path) -> Option<&Path> {
        self.paths
            .iter()
            .map(PathBuf::as_path)
            .find(|hidden| path.starts_with(hidden))
    }
}

/// What to hide. It fails closed: a Windows mount found is hidden, and makes the machine count
/// as WSL, even when no other sign says so.
pub fn hidden(read: &ReadFile<'_>, var: &Var<'_>) -> Hidden {
    let mounts = windows_mounts(read);
    if !is_wsl(read, var) && mounts.is_empty() {
        return Hidden::default();
    }
    let mut paths = vec![PathBuf::from(DRIVES)];
    for mount in mounts {
        add(&mut paths, mount);
    }
    paths.extend(HIDDEN_RUNTIME.map(PathBuf::from));
    Hidden {
        paths,
        var: Some(HIDDEN_VAR),
    }
}

fn add(list: &mut Vec<PathBuf>, path: PathBuf) {
    if list.iter().any(|known| path.starts_with(known)) {
        return;
    }
    list.retain(|known| !known.starts_with(&path));
    list.push(path);
}

#[cfg(test)]
#[path = "wsl_tests.rs"]
mod tests;
