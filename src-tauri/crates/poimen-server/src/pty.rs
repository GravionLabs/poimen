//! What the server does for a terminal's PTY that its `poimen-pty-host` does not (ADR 0009):
//! the default shell and terminal name, the input handle, and the batching of output before it
//! reaches the emulator. The PTY and the child live in the host (`host.rs`).

use poimen_protocol::ErrorCode;
use std::io::Write;
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// A shared handle on the input side of a terminal, so a blocking write can happen without
/// holding the server's global lock. Behind it is the terminal's host connection (`host.rs`).
#[derive(Clone)]
pub(crate) struct PtyWriter(std::sync::Arc<std::sync::Mutex<Box<dyn Write + Send>>>);

impl PtyWriter {
    pub fn new(writer: Box<dyn Write + Send>) -> Self {
        Self(std::sync::Arc::new(std::sync::Mutex::new(writer)))
    }

    pub fn write(&self, data: &[u8]) -> Result<(), String> {
        let mut w = self.0.lock().unwrap_or_else(|e| e.into_inner());
        w.write_all(data)
            .and_then(|()| w.flush())
            .map_err(|e| e.to_string())
    }
}

/// Unix: `$SHELL`, else `/bin/sh`. Windows: `pwsh.exe` on `PATH`, else `powershell.exe` on
/// `PATH`, else `%COMSPEC%`, else `cmd.exe`.
pub(crate) fn default_shell() -> String {
    if cfg!(windows) {
        let dirs = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
            .unwrap_or_default();
        windows_shell(&dirs, std::env::var("COMSPEC").ok(), |p| p.is_file())
    } else {
        std::env::var("SHELL")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "/bin/sh".into())
    }
}

/// The Windows [`default_shell`]: the full path of the first PowerShell found in `dirs`.
pub(crate) fn windows_shell(
    dirs: &[std::path::PathBuf],
    comspec: Option<String>,
    is_file: impl Fn(&Path) -> bool,
) -> String {
    ["pwsh.exe", "powershell.exe"]
        .iter()
        .find_map(|name| {
            dirs.iter()
                .filter(|d| !d.as_os_str().is_empty())
                .map(|d| d.join(name))
                .find(|p| is_file(p))
        })
        .map(|p| p.to_string_lossy().into_owned())
        .or_else(|| comspec.filter(|c| !c.is_empty()))
        .unwrap_or_else(|| "cmd.exe".into())
}

/// The argv of a new terminal (the user's shell without one) and whether it is a command of its
/// own ([`poimen_protocol::Terminal::from_command`]); the shell asked for by name (a restart of a
/// plain shell) is none.
pub(crate) fn command_of(
    command: Option<Vec<String>>,
) -> Result<(Vec<String>, bool), (ErrorCode, String)> {
    match command {
        Some(c) if c.first().is_none_or(String::is_empty) => {
            Err((ErrorCode::InvalidParams, "command must not be empty".into()))
        }
        Some(c) => {
            let from_command = c != [default_shell()];
            Ok((c, from_command))
        }
        None => Ok((vec![default_shell()], false)),
    }
}

/// The file name of a program path, for the default terminal name (on Windows without `.exe`).
pub(crate) fn program_name(program: &str) -> String {
    program_name_for(program, cfg!(windows))
}

pub(crate) fn program_name_for(program: &str, windows: bool) -> String {
    if !windows {
        return Path::new(program)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(program)
            .to_string();
    }
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    match name.len().checked_sub(4) {
        Some(i) if i > 0 && name.is_char_boundary(i) && name[i..].eq_ignore_ascii_case(".exe") => {
            name[..i].to_string()
        }
        _ => name.to_string(),
    }
}

/// Output is passed on in batches: what arrives within this time, up to [`MAX_BATCH`] bytes.
const COALESCE: Duration = Duration::from_millis(4);
pub(crate) const MAX_BATCH: usize = 32 * 1024;
/// Small output right after an input (an echo) is passed on without waiting for [`COALESCE`]
/// (#976): at most this many bytes in the first chunk of a batch.
pub(crate) const ECHO_BYTES: usize = 512;
/// How long after an input its output counts as interactive.
pub(crate) const ECHO_WINDOW: Duration = Duration::from_millis(150);

/// What the reader of a host hands to [`coalesce`].
pub(crate) enum Chunk {
    /// The bytes of an output record.
    Data(Vec<u8>),
    /// Output that ran before this server read the host: the replay of its ring when a server
    /// adopts it (#604). It rebuilds the grid; its terminal queries were answered back then (or
    /// by nobody) and are not answered again.
    Replay(Vec<u8>),
    /// The terminal ended: its child exited with the code, or its host is gone (`None`).
    End(Option<u32>),
}

/// Calls `on_output` with batches of the records of `rx` (what arrives within [`COALESCE`], up
/// to [`MAX_BATCH`] bytes), in order; `live` is false for a batch of [`Chunk::Replay`]s, and a
/// batch never mixes the two. Returns the exit code of [`Chunk::End`] once everything before it
/// was handed on (`None` also when the sender went away). A live batch that starts with at most
/// [`ECHO_BYTES`] while `interactive()` (an input came [`ECHO_WINDOW`] ago or less) does not
/// wait: it takes what is already queued and goes at once.
pub(crate) fn coalesce(
    rx: &Receiver<Chunk>,
    interactive: impl Fn() -> bool,
    mut on_output: impl FnMut(&[u8], bool),
) -> Option<u32> {
    let mut end: Option<Option<u32>> = None;
    // A chunk of the other kind that ended the last batch and starts the next.
    let mut carried: Option<(Vec<u8>, bool)> = None;
    while end.is_none() {
        let (mut batch, live) = match carried.take() {
            Some(first) => first,
            None => match rx.recv() {
                Ok(Chunk::Data(data)) => (data, true),
                Ok(Chunk::Replay(data)) => (data, false),
                Ok(Chunk::End(code)) => return code,
                Err(_) => return None,
            },
        };
        let wait = if live && batch.len() <= ECHO_BYTES && interactive() {
            Duration::ZERO
        } else {
            COALESCE
        };
        let deadline = Instant::now() + wait;
        while batch.len() < MAX_BATCH {
            let left = deadline.saturating_duration_since(Instant::now());
            let (data, kind) = match rx.recv_timeout(left) {
                Ok(Chunk::Data(d)) => (d, true),
                Ok(Chunk::Replay(d)) => (d, false),
                Ok(Chunk::End(code)) => {
                    end = Some(code);
                    break;
                }
                Err(RecvTimeoutError::Disconnected) => {
                    end = Some(None);
                    break;
                }
                Err(RecvTimeoutError::Timeout) => break,
            };
            if kind != live {
                carried = Some((data, kind));
                break;
            }
            batch.extend_from_slice(&data);
        }
        on_output(&batch, live);
    }
    end.flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    /// Records every `write` call of the PTY input.
    #[derive(Clone, Default)]
    struct Calls(Arc<Mutex<Vec<Vec<u8>>>>);

    impl Write for Calls {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().push(buf.to_vec());
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_mouse_report_reaches_the_pty_in_one_write_and_unchanged() {
        let calls = Calls::default();
        let writer = PtyWriter::new(Box::new(calls.clone()));
        writer.write(b"\x1b[<0;12;5M").unwrap();
        writer.write(b"\x1b[<0;12;5m").unwrap();
        assert_eq!(
            *calls.0.lock().unwrap(),
            vec![b"\x1b[<0;12;5M".to_vec(), b"\x1b[<0;12;5m".to_vec()]
        );
    }

    fn fed(chunks: Vec<Chunk>) -> (Vec<Vec<u8>>, Option<u32>) {
        let (tx, rx) = std::sync::mpsc::channel();
        for chunk in chunks {
            tx.send(chunk).unwrap();
        }
        drop(tx);
        let mut batches = Vec::new();
        let code = coalesce(&rx, || false, |b, _| batches.push(b.to_vec()));
        (batches, code)
    }

    #[test]
    fn replayed_and_live_output_never_share_a_batch_and_keep_their_order() {
        let (tx, rx) = std::sync::mpsc::channel();
        for chunk in [
            Chunk::Replay(b"old ".to_vec()),
            Chunk::Replay(b"older ".to_vec()),
            Chunk::Data(b"new".to_vec()),
            Chunk::Data(b"er".to_vec()),
            Chunk::Replay(b"x".to_vec()),
            Chunk::End(Some(1)),
        ] {
            tx.send(chunk).unwrap();
        }
        let mut batches = Vec::new();
        let code = coalesce(
            &rx,
            || false,
            |b, live| {
                batches.push((String::from_utf8(b.to_vec()).unwrap(), live));
            },
        );
        assert_eq!(
            batches,
            [
                ("old older ".to_string(), false),
                ("newer".to_string(), true),
                ("x".to_string(), false),
            ]
        );
        assert_eq!(code, Some(1));
    }

    #[test]
    fn queued_output_is_fed_in_one_batch_in_order_before_the_exit() {
        let (batches, code) = fed(vec![
            Chunk::Data(b"ab".to_vec()),
            Chunk::Data(b"cd".to_vec()),
            Chunk::End(Some(2)),
        ]);
        assert_eq!(batches, [b"abcd".to_vec()]);
        assert_eq!(code, Some(2));
    }

    #[test]
    fn a_batch_stops_at_max_batch_bytes() {
        let (batches, _) = fed(vec![
            Chunk::Data(vec![b'x'; MAX_BATCH]),
            Chunk::Data(b"y".to_vec()),
            Chunk::End(None),
        ]);
        assert_eq!(batches.len(), 2);
        assert_eq!(batches[0].len(), MAX_BATCH);
        assert_eq!(batches[1], b"y");
    }

    #[test]
    fn without_output_the_end_comes_at_once_and_a_lost_sender_is_no_code() {
        assert_eq!(fed(vec![Chunk::End(Some(0))]), (vec![], Some(0)));
        assert_eq!(
            fed(vec![Chunk::Data(b"z".to_vec())]),
            (vec![b"z".to_vec()], None)
        );
        assert_eq!(fed(vec![]), (vec![], None));
    }

    #[test]
    fn program_name_is_the_file_name() {
        assert_eq!(program_name("/usr/bin/zsh"), "zsh");
        assert_eq!(program_name("sh"), "sh");
        assert_eq!(program_name_for("/opt/x.exe", false), "x.exe");
    }

    #[test]
    fn a_windows_program_name_drops_the_directory_and_exe() {
        assert_eq!(
            program_name_for(r"C:\Program Files\PowerShell\7\pwsh.exe", true),
            "pwsh"
        );
        assert_eq!(program_name_for("CMD.EXE", true), "CMD");
        assert_eq!(program_name_for("tool", true), "tool");
        assert_eq!(program_name_for(".exe", true), ".exe");
    }

    #[test]
    fn the_windows_shell_prefers_pwsh_then_powershell_then_comspec() {
        let dirs = [PathBuf::new(), PathBuf::from("win"), PathBuf::from("ps7")];
        let ps7 = PathBuf::from("ps7").join("pwsh.exe");
        let win = PathBuf::from("win").join("powershell.exe");
        let found = |files: Vec<PathBuf>| move |p: &Path| files.iter().any(|f| f == p);
        let comspec = || Some(r"C:\Windows\cmd.exe".to_string());
        assert_eq!(
            windows_shell(&dirs, comspec(), found(vec![win.clone(), ps7.clone()])),
            ps7.to_string_lossy()
        );
        assert_eq!(
            windows_shell(&dirs, comspec(), found(vec![win.clone()])),
            win.to_string_lossy()
        );
        assert_eq!(
            windows_shell(&dirs, comspec(), found(vec![])),
            r"C:\Windows\cmd.exe"
        );
        assert_eq!(
            windows_shell(&dirs, Some(String::new()), found(vec![])),
            "cmd.exe"
        );
        assert_eq!(windows_shell(&[], None, found(vec![])), "cmd.exe");
    }

    /// Feeds `chunks` (all queued before the batch starts) with the given `interactive`.
    fn batched(interactive: bool, chunks: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
        let (tx, rx) = std::sync::mpsc::channel();
        for chunk in chunks {
            tx.send(Chunk::Data(chunk)).unwrap();
        }
        tx.send(Chunk::End(None)).unwrap();
        let mut batches = Vec::new();
        coalesce(&rx, move || interactive, |b, _| batches.push(b.to_vec()));
        batches
    }

    #[test]
    fn a_small_echo_after_input_is_passed_on_before_the_next_output_arrives() {
        let (tx, rx) = std::sync::mpsc::channel();
        let (out, got) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            coalesce(&rx, || true, |b, _| out.send(b.to_vec()).unwrap());
        });
        tx.send(Chunk::Data(b"a".to_vec())).unwrap();
        // Delivered with nothing else sent: no wait for the coalescing time (which here would
        // not end before the thread of this test does anything else).
        assert_eq!(got.recv_timeout(Duration::from_secs(5)).unwrap(), b"a");
        tx.send(Chunk::Data(b"b".to_vec())).unwrap();
        assert_eq!(got.recv_timeout(Duration::from_secs(5)).unwrap(), b"b");
        tx.send(Chunk::End(None)).unwrap();
        worker.join().unwrap();
    }

    #[test]
    fn an_echo_takes_what_is_queued_and_goes_without_more_waiting() {
        let chunks = vec![b"a".to_vec(), b"b".to_vec()];
        assert_eq!(batched(true, chunks.clone()), [b"ab".to_vec()]);
        assert_eq!(batched(false, chunks), [b"ab".to_vec()]);
    }

    #[test]
    fn output_larger_than_an_echo_is_still_coalesced_after_input() {
        let big = vec![b'x'; ECHO_BYTES + 1];
        let batches = batched(true, vec![big, b"later".to_vec()]);
        assert_eq!(batches.len(), 1);
        assert!(batches[0].ends_with(b"later"));
    }

    #[test]
    fn replayed_output_is_never_an_echo() {
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(Chunk::Replay(b"a".to_vec())).unwrap();
        tx.send(Chunk::Replay(b"b".to_vec())).unwrap();
        tx.send(Chunk::End(None)).unwrap();
        let mut batches = Vec::new();
        coalesce(&rx, || true, |b, _| batches.push(b.to_vec()));
        assert_eq!(batches, [b"ab".to_vec()]);
    }
}
