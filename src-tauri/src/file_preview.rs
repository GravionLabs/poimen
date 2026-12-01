//! The file preview tab (#1004): one file as text or image (#1331), or only a marker, and a watch
//! that says when the file changed. Nothing here writes: saving is `file_write.rs` (#1337).

use crate::file_write::{OwnWrites, content_hash};
use base64::{Engine, engine::general_purpose::STANDARD};
use notify::{RecursiveMode, Watcher};
use serde::Serialize;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

/// Largest file shown as text; above it only the size is sent.
pub const MAX_BYTES: u64 = 1024 * 1024;

/// Largest image shown; above it only the size is sent.
pub const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

/// How many bytes are searched for the start of an image; an SVG may open with long comments.
pub(crate) const IMAGE_SNIFF_BYTES: u64 = 64 * 1024;

/// How many bytes are searched for a NUL byte to tell a binary file.
const SNIFF_BYTES: usize = 8192;

/// What the preview tab may show of one file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Preview {
    Text {
        text: String,
        size: u64,
        /// [`content_hash`] of the file: what `preview_write` expects.
        hash: String,
    },
    /// A PNG, JPEG, GIF, WebP or SVG file whose content fits its extension. `data` is the file
    /// in base64.
    Image {
        mime: &'static str,
        data: String,
        size: u64,
    },
    /// A NUL byte near the start, or content that is not UTF-8.
    Binary { size: u64 },
    /// Over `limit` ([`MAX_BYTES`], or [`MAX_IMAGE_BYTES`] for an image); the content is not
    /// sent.
    TooLarge { size: u64, limit: u64 },
}

/// The MIME type of the image extension of `path`, `None` for any other file.
pub(crate) fn image_extension(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "svg" => Some("image/svg+xml"),
        _ => None,
    }
}

/// Whether `head`, the start of a file, is the content of the image type `mime`.
pub(crate) fn has_magic(mime: &str, head: &[u8]) -> bool {
    match mime {
        "image/png" => head.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" => head.starts_with(&[0xff, 0xd8, 0xff]),
        "image/gif" => head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a"),
        "image/webp" => head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP".as_slice()),
        "image/svg+xml" => is_svg(head),
        _ => false,
    }
}

/// Whether the first element is `<svg>`. SVG has no magic bytes: a byte order mark, white space,
/// the XML declaration, processing instructions, comments and a doctype may come before it.
fn is_svg(head: &[u8]) -> bool {
    let text = String::from_utf8_lossy(head);
    let mut rest = text.trim_start_matches('\u{feff}').trim_start();
    loop {
        let end = if rest.starts_with("<?") {
            "?>"
        } else if rest.starts_with("<!--") {
            "-->"
        } else if rest.starts_with("<!DOCTYPE") {
            // An internal subset (`[ … ]`) holds `>` of its own.
            match (rest.find('['), rest.find('>')) {
                (Some(open), Some(close)) if open < close => "]>",
                _ => ">",
            }
        } else {
            break;
        };
        let Some(at) = rest.find(end) else {
            return false;
        };
        rest = rest[at + end.len()..].trim_start();
    }
    rest.strip_prefix("<svg")
        .and_then(|after| after.chars().next())
        .is_some_and(|c| c.is_whitespace() || c == '>' || c == '/')
}

/// At most `max` bytes from the start of `path`.
pub(crate) fn read_up_to(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(max).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// The preview of a file with an image extension; `None` when its content is not that image, so
/// the rules for any other file apply.
fn read_image(path: &Path, mime: &'static str, size: u64) -> Result<Option<Preview>, String> {
    if !has_magic(mime, &read_up_to(path, IMAGE_SNIFF_BYTES)?) {
        return Ok(None);
    }
    let too_large = |size| Preview::TooLarge {
        size,
        limit: MAX_IMAGE_BYTES,
    };
    if size > MAX_IMAGE_BYTES {
        return Ok(Some(too_large(size)));
    }
    let bytes = read_up_to(path, MAX_IMAGE_BYTES + 1)?;
    let size = bytes.len() as u64;
    // The file grew between the check and the read.
    if size > MAX_IMAGE_BYTES {
        return Ok(Some(too_large(size)));
    }
    Ok(Some(Preview::Image {
        mime,
        data: STANDARD.encode(&bytes),
        size,
    }))
}

/// Whether the content has a NUL byte near its start.
pub(crate) fn is_binary(bytes: &[u8]) -> bool {
    bytes[..bytes.len().min(SNIFF_BYTES)].contains(&0)
}

/// Reads `path` (an absolute path of a regular file) for the preview.
pub fn read(path: &str) -> Result<Preview, String> {
    let path = Path::new(path);
    if !path.is_absolute() || path.to_string_lossy().contains('\0') {
        return Err("The path is not absolute".into());
    }
    let meta = std::fs::metadata(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "The file does not exist".to_owned(),
        _ => e.to_string(),
    })?;
    if !meta.is_file() {
        return Err("Not a file".into());
    }
    let size = meta.len();
    if let Some(mime) = image_extension(path)
        && let Some(preview) = read_image(path, mime, size)?
    {
        return Ok(preview);
    }
    let too_large = |size| Preview::TooLarge {
        size,
        limit: MAX_BYTES,
    };
    if size > MAX_BYTES {
        return Ok(too_large(size));
    }
    let bytes = read_up_to(path, MAX_BYTES + 1)?;
    // The file grew between the check and the read.
    if bytes.len() as u64 > MAX_BYTES {
        return Ok(too_large(bytes.len() as u64));
    }
    if is_binary(&bytes) {
        return Ok(Preview::Binary { size });
    }
    let hash = content_hash(&bytes);
    match String::from_utf8(bytes) {
        Ok(text) => Ok(Preview::Text { text, size, hash }),
        Err(_) => Ok(Preview::Binary { size }),
    }
}

/// The preview of one file for the webview. Read only.
#[tauri::command]
pub async fn preview_read(path: String) -> Result<Preview, String> {
    tauri::async_runtime::spawn_blocking(move || read(&path))
        .await
        .map_err(|e| e.to_string())?
}

pub(crate) enum Msg {
    Changed,
    Stop,
}

/// A running watch of one file or directory; dropping it stops the thread and the file watcher.
pub struct Handle {
    stop: Sender<Msg>,
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = self.stop.send(Msg::Stop);
    }
}

/// Calls `changed` once per burst of [`Msg::Changed`] until [`Msg::Stop`]: when the channel was
/// quiet for a moment, or after `max_burst` of a stream that does not pause.
pub(crate) fn coalesce(rx: Receiver<Msg>, max_burst: Option<Duration>, changed: impl Fn()) {
    while let Ok(Msg::Changed) = rx.recv() {
        let start = Instant::now();
        while max_burst.is_none_or(|max| start.elapsed() < max) {
            match rx.recv_timeout(Duration::from_millis(60)) {
                Ok(Msg::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                Ok(Msg::Changed) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => break,
            }
        }
        changed();
    }
}

/// Watches the entries of the directory `dir` (not below them) and calls `changed` after the
/// events `wanted` accepts, bursts coalesced as in [`coalesce`].
pub(crate) fn watch_events(
    dir: &Path,
    max_burst: Option<Duration>,
    wanted: impl Fn(&notify::Event) -> bool + Send + 'static,
    changed: impl Fn() + Send + 'static,
) -> Option<Handle> {
    let (tx, rx) = mpsc::channel();
    let notifier = tx.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if let Ok(event) = event
            && wanted(&event)
        {
            let _ = notifier.send(Msg::Changed);
        }
    })
    .ok()?;
    watcher.watch(dir, RecursiveMode::NonRecursive).ok()?;
    std::thread::spawn(move || {
        // The watcher lives as long as this thread.
        let _watcher = watcher;
        coalesce(rx, max_burst, changed);
    });
    Some(Handle { stop: tx })
}

/// Calls `changed` after every change of the file `path` (bursts coalesced). The directory is
/// watched, not the file, so a replace through rename (most editors, agents) is seen too.
pub fn watch(path: PathBuf, changed: impl Fn() + Send + 'static) -> Option<Handle> {
    let dir = path.parent()?.to_path_buf();
    watch_events(
        &dir,
        None,
        move |event| event.paths.contains(&path),
        changed,
    )
}

/// The running watches by path, and what the app wrote itself.
#[derive(Default)]
pub struct Watches {
    running: Mutex<HashMap<String, Handle>>,
    pub(crate) own: OwnWrites,
}

/// [`watch`] without the changes that left the file as the app itself wrote it (#1337).
pub(crate) fn watch_outside(
    path: PathBuf,
    own: OwnWrites,
    changed: impl Fn() + Send + 'static,
) -> Option<Handle> {
    let file = path.clone();
    watch(path, move || {
        if !own.is_own(&file) {
            changed();
        }
    })
}

/// Starts the watch of `path`: a `file-preview` event `{ path }` follows each change. Watching the
/// same path again replaces the watch. Read only.
#[tauri::command]
pub fn preview_watch(app: AppHandle, watches: State<'_, Watches>, path: String) {
    let name = path.clone();
    let handle = watch_outside(PathBuf::from(&path), watches.own.clone(), move || {
        let _ = app.emit("file-preview", serde_json::json!({ "path": name }));
    });
    if let Ok(mut map) = watches.running.lock() {
        match handle {
            Some(h) => map.insert(path, h),
            None => map.remove(&path),
        };
    }
}

/// Stops the watch of `path`.
#[tauri::command]
pub fn preview_unwatch(watches: State<'_, Watches>, path: String) {
    if let Ok(mut map) = watches.running.lock() {
        map.remove(&path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    fn temp(name: &str) -> TestDir {
        TestDir::new(&format!("poimen-preview-{name}-"))
    }

    fn path_of(file: &Path) -> String {
        file.to_string_lossy().into_owned()
    }

    #[test]
    fn text_is_returned_with_its_size() {
        let dir = temp("text");
        let file = dir.join("a.md");
        std::fs::write(&file, "# Plan\n").unwrap();
        assert_eq!(
            read(&path_of(&file)),
            Ok(Preview::Text {
                text: "# Plan\n".into(),
                size: 7,
                hash: content_hash(b"# Plan\n"),
            })
        );
    }

    #[test]
    fn a_nul_byte_or_invalid_utf8_is_binary() {
        let dir = temp("binary");
        let nul = dir.join("a.bin");
        std::fs::write(&nul, b"ab\0cd").unwrap();
        assert_eq!(read(&path_of(&nul)), Ok(Preview::Binary { size: 5 }));
        let bad = dir.join("b.txt");
        std::fs::write(&bad, [0xff, 0xfe, 0x41]).unwrap();
        assert_eq!(read(&path_of(&bad)), Ok(Preview::Binary { size: 3 }));
    }

    #[test]
    fn a_file_over_one_mebibyte_is_not_read() {
        let dir = temp("large");
        let file = dir.join("big.txt");
        std::fs::write(&file, vec![b'a'; MAX_BYTES as usize + 1]).unwrap();
        assert_eq!(
            read(&path_of(&file)),
            Ok(Preview::TooLarge {
                size: MAX_BYTES + 1,
                limit: MAX_BYTES
            })
        );
        let exact = dir.join("exact.txt");
        std::fs::write(&exact, vec![b'a'; MAX_BYTES as usize]).unwrap();
        assert!(matches!(read(&path_of(&exact)), Ok(Preview::Text { .. })));
    }

    #[test]
    fn a_missing_file_a_directory_and_a_relative_path_are_errors() {
        let dir = temp("errors");
        assert_eq!(
            read(&path_of(&dir.join("none.txt"))),
            Err("The file does not exist".into())
        );
        assert_eq!(read(&path_of(&dir)), Err("Not a file".into()));
        assert_eq!(read("a.txt"), Err("The path is not absolute".into()));
    }

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

    #[test]
    fn each_image_type_is_returned_with_its_mime_type_and_bytes() {
        let dir = temp("images");
        let cases: [(&str, &[u8], &str); 8] = [
            ("a.png", PNG, "image/png"),
            ("a.jpg", b"\xff\xd8\xff\xe0\0\x10JFIF", "image/jpeg"),
            ("a.JPEG", b"\xff\xd8\xff\xe1", "image/jpeg"),
            ("a.gif", b"GIF89a\x01\0", "image/gif"),
            ("b.gif", b"GIF87a\x01\0", "image/gif"),
            ("a.webp", b"RIFF\x24\0\0\0WEBPVP8 ", "image/webp"),
            ("a.svg", b"<svg xmlns='x'/>", "image/svg+xml"),
            (
                "b.SVG",
                b"\xef\xbb\xbf<?xml version=\"1.0\"?>\n<!-- by <x> -->\n<!DOCTYPE svg [\n<!ENTITY a \"b\">\n]>\n<svg>\n</svg>",
                "image/svg+xml",
            ),
        ];
        for (name, content, mime) in cases {
            let file = dir.join(name);
            std::fs::write(&file, content).unwrap();
            assert_eq!(
                read(&path_of(&file)),
                Ok(Preview::Image {
                    mime,
                    data: STANDARD.encode(content),
                    size: content.len() as u64
                }),
                "{name}"
            );
        }
    }

    #[test]
    fn an_image_under_another_extension_or_with_other_content_is_not_an_image() {
        let dir = temp("wrong");
        for name in ["a.bin", "a.jpg", "a.gif", "a.webp", "png"] {
            let file = dir.join(name);
            std::fs::write(&file, PNG).unwrap();
            assert_eq!(
                read(&path_of(&file)),
                Ok(Preview::Binary {
                    size: PNG.len() as u64
                }),
                "{name}"
            );
        }
        for (name, content) in [
            ("a.png", "not a png"),
            ("a.svg", "<html><svg/></html>"),
            ("b.svg", "<svgz>"),
            ("c.svg", "<!-- never closed <svg>"),
            ("d.webp", "RIFF"),
            ("e.txt", "<svg/>"),
        ] {
            let file = dir.join(name);
            std::fs::write(&file, content).unwrap();
            assert_eq!(
                read(&path_of(&file)),
                Ok(Preview::Text {
                    text: content.into(),
                    size: content.len() as u64,
                    hash: content_hash(content.as_bytes()),
                }),
                "{name}"
            );
        }
    }

    #[test]
    fn an_image_is_shown_up_to_twenty_mebibytes() {
        let dir = temp("large-image");
        let file = dir.join("big.png");
        let mut bytes = PNG.to_vec();
        bytes.resize(MAX_IMAGE_BYTES as usize, 0);
        std::fs::write(&file, &bytes).unwrap();
        assert!(matches!(
            read(&path_of(&file)),
            Ok(Preview::Image {
                size: MAX_IMAGE_BYTES,
                ..
            })
        ));
        bytes.push(0);
        std::fs::write(&file, &bytes).unwrap();
        assert_eq!(
            read(&path_of(&file)),
            Ok(Preview::TooLarge {
                size: MAX_IMAGE_BYTES + 1,
                limit: 20 * 1024 * 1024
            })
        );
    }

    #[test]
    fn a_large_file_that_only_has_an_image_extension_keeps_the_text_limit() {
        let dir = temp("fake-image");
        let file = dir.join("big.png");
        std::fs::write(&file, vec![b'a'; MAX_BYTES as usize + 1]).unwrap();
        assert_eq!(
            read(&path_of(&file)),
            Ok(Preview::TooLarge {
                size: MAX_BYTES + 1,
                limit: MAX_BYTES
            })
        );
    }

    #[test]
    fn the_content_security_policy_lets_blob_images_load() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let csp = &config["app"]["security"]["csp"];
        // No policy, or one that names `blob:` for images.
        assert!(
            csp.is_null()
                || csp.as_str().is_some_and(|policy| policy
                    .split(';')
                    .any(|rule| rule.trim().starts_with("img-src") && rule.contains("blob:"))),
            "{csp}"
        );
    }

    #[test]
    fn the_wire_shape_is_tagged_by_state() {
        let json = serde_json::to_value(Preview::TooLarge { size: 3, limit: 2 }).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "state": "too_large", "size": 3, "limit": 2 })
        );
        let json = serde_json::to_value(Preview::Image {
            mime: "image/png",
            data: "eA==".into(),
            size: 1,
        })
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "state": "image", "mime": "image/png", "data": "eA==", "size": 1 })
        );
        let json = serde_json::to_value(Preview::Text {
            text: "x".into(),
            size: 1,
            hash: "h".into(),
        })
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "state": "text", "text": "x", "size": 1, "hash": "h" })
        );
    }

    #[test]
    fn a_change_of_the_file_is_reported() {
        let dir = temp("watch");
        let file = dir.join("plan.md");
        std::fs::write(&file, "one").unwrap();
        let (tx, rx) = mpsc::channel();
        let _handle = watch(file.clone(), move || {
            let _ = tx.send(());
        })
        .expect("the directory can be watched");
        std::fs::write(&file, "two").unwrap();
        assert!(rx.recv_timeout(Duration::from_secs(10)).is_ok());
    }
}
