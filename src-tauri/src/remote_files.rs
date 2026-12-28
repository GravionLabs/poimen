//! Pasted images and dropped files of a pane on a remote machine (#1013): the bytes of local files
//! go to the machine through its `poimen-server` (`file.write`) and the terminal view types the
//! paths there. The limits of a local image paste apply ([`crate::paste`]: png, jpeg, gif and webp,
//! at most 20 MiB); every file is checked before the first byte is sent, and one that fails gives
//! no path at all.

use crate::SharedMachines;
use crate::backend::ServerBackend;
use crate::paste::MAX_BYTES;
use poimen_client::ClientError;
use poimen_client::protocol::ErrorCode;
use serde::Serialize;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use tauri::State;
use tauri::ipc::Channel;

/// The extensions of the types a local image paste accepts.
const EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

/// How far a transfer is, in bytes of all its files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Progress {
    sent: u64,
    total: u64,
}

/// A local file that may be sent.
struct Checked {
    path: PathBuf,
    name: String,
    len: u64,
}

/// Why a request to the server of `machine` failed.
fn error_text(machine: &str, e: ClientError) -> String {
    match e {
        ClientError::Server {
            code: ErrorCode::UnknownMethod,
            ..
        } => format!(
            "the poimen-server on {machine} is too old to take files: update it (Settings, Machines)"
        ),
        ClientError::Server { message, .. } => message,
        other => other.to_string(),
    }
}

fn too_large(name: &str) -> String {
    format!("{name} is larger than 20 MiB")
}

fn check(path: &str) -> Result<Checked, String> {
    let path = PathBuf::from(path);
    let name = (path.file_name().and_then(|n| n.to_str()))
        .ok_or_else(|| format!("{} has no file name", path.display()))?
        .to_owned();
    let meta = fs::metadata(&path).map_err(|e| format!("cannot read {name}: {e}"))?;
    if meta.is_dir() {
        return Err(format!(
            "{name} is a directory: only files can be sent to a remote machine"
        ));
    }
    let extension = (path.extension().and_then(|e| e.to_str())).map(str::to_ascii_lowercase);
    if !meta.is_file() || !extension.is_some_and(|e| EXTENSIONS.contains(&e.as_str())) {
        return Err(format!(
            "the type of {name} is not supported on a remote machine (png, jpeg, gif, webp)"
        ));
    }
    if meta.len() == 0 {
        return Err(format!("{name} is empty"));
    }
    if meta.len() > MAX_BYTES as u64 {
        return Err(too_large(&name));
    }
    let len = meta.len();
    Ok(Checked { path, name, len })
}

/// The bytes of a checked file, also when it grew since: never more than the limit.
fn read(path: &Path, name: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("cannot read {name}: {e}"))?;
    if bytes.len() > MAX_BYTES {
        return Err(too_large(name));
    }
    Ok(bytes)
}

/// Sends one file (name, bytes, progress in bytes of the file) and gives its path on the machine.
type Upload<'a> = dyn FnMut(&str, Vec<u8>, &mut dyn FnMut(u64)) -> Result<String, ClientError> + 'a;

/// Sends the local files `paths` with `upload`; the paths on the machine, in the same order.
fn send(
    machine: &str,
    paths: &[String],
    upload: &mut Upload,
    progress: &dyn Fn(Progress),
) -> Result<Vec<String>, String> {
    let files = (paths.iter().map(|p| check(p))).collect::<Result<Vec<_>, _>>()?;
    let total = files.iter().map(|f| f.len).sum();
    let mut before = 0;
    let mut sent = Vec::new();
    progress(Progress { sent: 0, total });
    for file in files {
        let bytes = read(&file.path, &file.name)?;
        let mut report = |n: u64| {
            let sent = (before + n).min(total);
            progress(Progress { sent, total });
        };
        let path = upload(&file.name, bytes, &mut report)
            .map_err(|e| format!("{}: {}", file.name, error_text(machine, e)))?;
        sent.push(path);
        before += file.len;
    }
    Ok(sent)
}

/// Sends the local files `paths` to `machine` and returns their paths there; `on_progress` gets
/// how far it is. An error sends no path: the caller types nothing.
#[tauri::command]
pub async fn remote_files_send(
    machines: State<'_, SharedMachines>,
    machine: String,
    paths: Vec<String>,
    on_progress: Channel<Progress>,
) -> Result<Vec<String>, String> {
    let backend = machines.connected_backend(&machine)?;
    tauri::async_runtime::spawn_blocking(move || {
        let client = backend.agent_client().ok_or("no client for the machine")?;
        send(
            &machine,
            &paths,
            &mut |name, bytes, progress| client.write_file(name, bytes, progress),
            &|p| {
                let _ = on_progress.send(p);
            },
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;
    use std::cell::RefCell;

    /// What a run uploaded, its result and its progress.
    type Run = (
        Vec<(String, Vec<u8>)>,
        Result<Vec<String>, String>,
        Vec<(u64, u64)>,
    );

    /// Sends the files `names` of `dir`; the machine answers `/m/<name>`, or fails for `b.png`
    /// with `fail`.
    fn run(dir: &TestDir, names: &[&str], fail: Option<ErrorCode>) -> Run {
        let paths: Vec<String> = (names.iter())
            .map(|n| dir.join(n).display().to_string())
            .collect();
        let mut uploads = Vec::new();
        let seen = RefCell::new(Vec::new());
        let result = send(
            "box",
            &paths,
            &mut |name, bytes, progress| {
                if let (Some(code), "b.png") = (fail, name) {
                    let message = "no space left".into();
                    return Err(ClientError::Server { code, message });
                }
                progress(bytes.len() as u64);
                uploads.push((name.to_owned(), bytes));
                Ok(format!("/m/{name}"))
            },
            &|p| seen.borrow_mut().push((p.sent, p.total)),
        );
        (uploads, result, seen.into_inner())
    }

    fn files(tag: &str) -> TestDir {
        let dir = TestDir::new(&format!("poimen-remote-files-{tag}-"));
        fs::create_dir_all(dir.join("folder.png")).unwrap();
        fs::write(dir.join("a.PNG"), b"aaa").unwrap();
        fs::write(dir.join("b.png"), b"b").unwrap();
        fs::write(dir.join("notes.txt"), b"t").unwrap();
        fs::write(dir.join("empty.png"), b"").unwrap();
        let big = fs::File::create(dir.join("big.png")).unwrap();
        big.set_len(20 * 1024 * 1024 + 1).unwrap();
        dir
    }

    #[test]
    fn sends_the_files_and_reports_the_progress_of_all() {
        let dir = files("send");
        let (uploads, result, progress) = run(&dir, &["a.PNG", "b.png"], None);
        assert_eq!(result.unwrap(), ["/m/a.PNG", "/m/b.png"]);
        assert_eq!(uploads[0], ("a.PNG".into(), b"aaa".to_vec()));
        assert_eq!(uploads[1], ("b.png".into(), b"b".to_vec()));
        assert_eq!(progress, [(0, 4), (3, 4), (4, 4)]);
    }

    #[test]
    fn one_refused_file_sends_nothing_and_says_why() {
        let dir = files("refuse");
        for (name, why) in [
            ("folder.png", "directory"),
            ("notes.txt", "type"),
            ("empty.png", "empty"),
            ("big.png", "20 MiB"),
            ("missing.png", "cannot read"),
        ] {
            let (uploads, result, _) = run(&dir, &["a.PNG", name], None);
            let error = result.unwrap_err();
            assert!(error.contains(name) && error.contains(why), "{error}");
            assert!(uploads.is_empty(), "{name}");
        }
    }

    #[test]
    fn a_failed_upload_gives_no_path() {
        let dir = files("fail");
        let (_, result, _) = run(&dir, &["a.PNG", "b.png"], Some(ErrorCode::Internal));
        assert_eq!(result.unwrap_err(), "b.png: no space left");
    }

    #[test]
    fn a_server_without_the_request_gets_an_update_hint() {
        let dir = files("old");
        let (_, result, _) = run(&dir, &["b.png"], Some(ErrorCode::UnknownMethod));
        let error = result.unwrap_err();
        assert!(
            error.contains("box is too old") && error.contains("update it"),
            "{error}"
        );
    }
}
