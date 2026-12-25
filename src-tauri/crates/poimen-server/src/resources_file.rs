//! The samples file `resources.jsonl` (#2398): every sample the sampler of [`super`]
//! takes, one JSON object per line, for tools that read the file without calling poimen.
//!
//! The file lies next to `server.json`, is private (mode 0600) and append-only. A full file moves
//! to `resources.1.jsonl` (replacing an older one), so at most two files exist. The format is
//! documented in `docs/protocol.md` ("Resource samples file").

use std::io::Write;
use std::path::{Path, PathBuf};

use poimen_protocol::{MemoryKind, ResourceSample, TerminalProcess};
use serde::Serialize;

/// Name of the samples file.
const FILE: &str = "resources.jsonl";
/// Name of the file a full one moves to.
const OLD_FILE: &str = "resources.1.jsonl";
/// Size at which the file moves to [`OLD_FILE`]: at most twice this on disk.
pub(crate) const MAX_FILE: u64 = 8 * 1024 * 1024;
/// The format version of a line: a breaking change raises it, an added field does not.
const VERSION: u32 = 1;

/// `resources.jsonl` next to the state file.
pub(crate) fn path(state_file: &Path) -> PathBuf {
    state_file.with_file_name(FILE)
}

/// What the sampler knows of a terminal besides the sample: read from the terminal list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Context {
    pub space_id: String,
    pub cwd: String,
    pub agent: Option<String>,
    pub session_id: Option<String>,
}

/// One line of the file.
#[derive(Serialize)]
struct Line<'a> {
    v: u32,
    at_ms: u64,
    terminal_id: &'a str,
    space_id: &'a str,
    cwd: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    agent: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    session_id: Option<&'a str>,
    memory_bytes: u64,
    memory_kind: MemoryKind,
    cpu_percent: f64,
    processes: &'a [TerminalProcess],
}

/// The line (without its newline) of `sample` of `terminal_id`; `processes` are its largest.
pub(crate) fn line(
    terminal_id: &str,
    context: &Context,
    sample: &ResourceSample,
    processes: &[TerminalProcess],
) -> String {
    let line = Line {
        v: VERSION,
        at_ms: sample.at_ms,
        terminal_id,
        space_id: &context.space_id,
        cwd: &context.cwd,
        agent: context.agent.as_deref(),
        session_id: context.session_id.as_deref(),
        memory_bytes: sample.memory_bytes,
        memory_kind: sample.memory_kind,
        cpu_percent: sample.cpu_percent,
        processes,
    };
    serde_json::to_string(&line).unwrap_or_default()
}

/// Appends `lines` to `file`, each with its newline in one write, after moving a file that
/// `cap` would not hold to `resources.1.jsonl` next to it.
pub(crate) fn append(file: &Path, cap: u64, lines: &[String]) -> std::io::Result<()> {
    let _writing = crate::sealed::writing(file)?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    for line in lines {
        let size = std::fs::metadata(file).map_or(0, |m| m.len());
        let add = u64::try_from(line.len() + 1).unwrap_or(u64::MAX);
        if size > 0 && size.saturating_add(add) > cap {
            std::fs::rename(file, file.with_file_name(OLD_FILE))?;
        }
        let mut text = String::with_capacity(line.len() + 1);
        text.push_str(line);
        text.push('\n');
        open(file)?.write_all(text.as_bytes())?;
    }
    Ok(())
}

/// Opens `file` for appending, created private (0600).
fn open(file: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(file)
}
