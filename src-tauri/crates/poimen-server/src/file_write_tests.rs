//! Unit tests of the checks of `file.write` (a module of `file_write.rs`): the names, the upload ids,
//! the chunks and the sweep, each with the inputs the server refuses.

use super::*;

use std::fs::File;
use std::time::Duration;

use poimen_protocol::encode_bytes;

use crate::test_dir::TestDir;

fn chunk(name: &str, size: u64, offset: u64, data: &[u8]) -> FileWrite {
    FileWrite {
        upload: None,
        name: name.into(),
        size,
        offset,
        data: encode_bytes(data),
    }
}

fn refused_with(result: Result<(), Refusal>) -> ErrorCode {
    result.expect_err("refused").0
}

#[test]
fn a_bare_name_is_accepted() {
    for name in ["a.png", "a b's.png", ".hidden", "a..b", "é.png"] {
        assert_eq!(check_name(name), Ok(()), "{name:?}");
    }
    let limit = "a".repeat(MAX_NAME);
    assert_eq!(check_name(&limit), Ok(()));
}

#[test]
fn a_name_with_a_separator_of_either_system_is_refused() {
    for name in ["../x.png", "/etc/x", "a/b", "a\\b", "C:\\x.png"] {
        assert_eq!(
            refused_with(check_name(name)),
            ErrorCode::InvalidParams,
            "{name:?}"
        );
    }
}

#[test]
fn dot_dot_dot_and_empty_names_are_refused() {
    for name in ["..", ".", ""] {
        assert_eq!(
            refused_with(check_name(name)),
            ErrorCode::InvalidParams,
            "{name:?}"
        );
    }
}

#[test]
fn a_control_character_is_refused() {
    for name in ["a\nb", "a\u{1b}b", "a\0b", "a\u{7f}b", "a\tb"] {
        assert_eq!(
            refused_with(check_name(name)),
            ErrorCode::InvalidParams,
            "{name:?}"
        );
    }
}

#[test]
fn the_length_limit_counts_bytes() {
    let at_limit = "a".repeat(255);
    assert_eq!(check_name(&at_limit), Ok(()));
    let over = "a".repeat(256);
    assert_eq!(refused_with(check_name(&over)), ErrorCode::InvalidParams);
    // 128 two-byte characters are 256 bytes: refused although the count is 128.
    let multibyte = "é".repeat(128);
    assert_eq!(
        refused_with(check_name(&multibyte)),
        ErrorCode::InvalidParams
    );
}

#[cfg(windows)]
#[test]
fn a_drive_prefix_is_refused_on_windows() {
    assert_eq!(
        refused_with(check_name("C:x.png")),
        ErrorCode::InvalidParams
    );
}

#[cfg(not(windows))]
#[test]
fn a_drive_prefix_is_a_plain_name_off_windows() {
    assert_eq!(check_name("C:x.png"), Ok(()));
}

#[test]
fn an_upload_id_has_lowercase_letters_digits_and_dashes_only() {
    for id in ["f1-0a", "f9-00", "a", "x-y-z"] {
        assert!(is_upload_id(id), "{id:?}");
    }
    let longest = "a".repeat(64);
    assert!(is_upload_id(&longest));
}

#[test]
fn an_upload_id_that_could_leave_the_directory_is_refused() {
    let too_long = "a".repeat(65);
    for id in [
        "",
        "../state",
        "a/b",
        "a.b",
        "F1",
        "a_b",
        " a",
        "a\n",
        "é",
        too_long.as_str(),
    ] {
        assert!(!is_upload_id(id), "{id:?}");
    }
}

#[test]
fn a_chunk_with_its_bytes_is_accepted_and_decoded() {
    let data = check_chunk(&chunk("a.png", 3, 0, b"abc")).unwrap();
    assert_eq!(data, b"abc");
}

#[test]
fn a_chunk_that_ends_exactly_at_the_size_is_accepted() {
    assert!(check_chunk(&chunk("a.png", 3, 2, b"c")).is_ok());
    assert!(check_chunk(&chunk("a.png", 3, 0, b"abc")).is_ok());
}

#[test]
fn a_file_of_the_largest_size_is_accepted() {
    let size = FILE_WRITE_MAX_BYTES;
    assert!(check_chunk(&chunk("a.png", size, 0, b"x")).is_ok());
}

#[test]
fn an_empty_file_is_refused() {
    // The data is not empty, so only the size check refuses this chunk.
    let p = chunk("a.png", 0, 0, b"x");
    let (code, message) = check_chunk(&p).map(drop).expect_err("refused");
    assert_eq!(code, ErrorCode::InvalidParams);
    assert_eq!(message, "the file is empty");
}

#[test]
fn an_empty_chunk_of_a_non_empty_file_is_refused() {
    let p = chunk("a.png", 3, 0, b"");
    let (code, message) = check_chunk(&p).map(drop).expect_err("refused");
    assert_eq!(code, ErrorCode::InvalidParams);
    assert_eq!(message, "a chunk has 1 byte to 1 MiB");
}

#[test]
fn a_file_over_the_largest_size_is_refused() {
    let p = chunk("a.png", FILE_WRITE_MAX_BYTES + 1, 0, b"x");
    assert_eq!(
        refused_with(check_chunk(&p).map(drop)),
        ErrorCode::InvalidParams
    );
}

#[test]
fn a_chunk_of_the_largest_size_is_accepted_and_one_more_byte_is_refused() {
    let full = vec![0u8; FILE_WRITE_MAX_CHUNK];
    let size = FILE_WRITE_MAX_CHUNK as u64;
    assert!(check_chunk(&chunk("a.png", size, 0, &full)).is_ok());
    let over = vec![0u8; FILE_WRITE_MAX_CHUNK + 1];
    let p = chunk("a.png", size + 1, 0, &over);
    assert_eq!(
        refused_with(check_chunk(&p).map(drop)),
        ErrorCode::InvalidParams
    );
}

#[test]
fn data_that_is_not_base64_is_refused() {
    let mut p = chunk("a.png", 3, 0, b"abc");
    p.data = "***".into();
    assert_eq!(
        refused_with(check_chunk(&p).map(drop)),
        ErrorCode::InvalidParams
    );
}

#[test]
fn a_chunk_past_the_end_of_the_file_is_refused() {
    let p = chunk("a.png", 3, 1, b"abc");
    assert_eq!(
        refused_with(check_chunk(&p).map(drop)),
        ErrorCode::InvalidParams
    );
}

#[test]
fn an_offset_that_overflows_is_refused() {
    let p = chunk("a.png", 3, u64::MAX, b"a");
    assert_eq!(
        refused_with(check_chunk(&p).map(drop)),
        ErrorCode::InvalidParams
    );
}

#[test]
fn a_chunk_with_a_bad_name_is_refused() {
    let p = chunk("../x.png", 1, 0, b"x");
    assert_eq!(
        refused_with(check_chunk(&p).map(drop)),
        ErrorCode::InvalidParams
    );
}

/// Sets the modification time of `path` (a file, or a directory on Unix).
fn age(path: &Path, when: SystemTime) {
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(when)
        .unwrap();
}

#[test]
fn an_upload_just_under_24_hours_old_is_kept() {
    let root = TestDir::new("sweep-keep");
    let upload = root.join("f1-0a");
    std::fs::write(&upload, b"x").unwrap();
    let start = UNIX_EPOCH + Duration::from_secs(1_000_000);
    age(&upload, start);
    sweep(&root, start + MAX_AGE - Duration::from_secs(1));
    assert!(upload.exists());
}

#[test]
fn an_upload_of_exactly_24_hours_is_removed() {
    let root = TestDir::new("sweep-remove");
    let upload = root.join("f1-0a");
    std::fs::write(&upload, b"x").unwrap();
    let start = UNIX_EPOCH + Duration::from_secs(1_000_000);
    age(&upload, start);
    sweep(&root, start + MAX_AGE);
    assert!(!upload.exists());
}

#[test]
fn an_upload_directory_is_removed_with_its_files() {
    let root = TestDir::new("sweep-dir");
    let dir = root.join("f1-0a");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("a.png"), b"x").unwrap();
    sweep(&root, SystemTime::now() + MAX_AGE + Duration::from_secs(60));
    assert!(!dir.exists());
}

#[test]
fn a_file_stamped_in_the_future_is_kept() {
    let root = TestDir::new("sweep-future");
    let upload = root.join("f1-0a");
    std::fs::write(&upload, b"x").unwrap();
    let start = UNIX_EPOCH + Duration::from_secs(1_000_000);
    age(&upload, start + Duration::from_secs(60));
    sweep(&root, start);
    assert!(upload.exists());
}

#[test]
fn a_missing_directory_is_not_an_error() {
    let root = TestDir::new("sweep-missing");
    sweep(&root.join("absent"), SystemTime::now());
}

#[cfg(unix)]
#[test]
fn a_dangling_link_is_removed() {
    // Following the link fails, so only a sweep that reads the link itself removes it.
    let root = TestDir::new("sweep-dangling");
    let link = root.join("f1-0a");
    std::os::unix::fs::symlink(root.join("absent"), &link).unwrap();
    sweep(&root, SystemTime::now() + MAX_AGE + Duration::from_secs(60));
    assert!(std::fs::symlink_metadata(&link).is_err());
}

#[cfg(unix)]
#[test]
fn a_link_is_removed_and_its_target_is_not_followed() {
    let root = TestDir::new("sweep-link");
    let outside = TestDir::new("sweep-target");
    let target = outside.join("keep.png");
    std::fs::write(&target, b"x").unwrap();
    let link = root.join("f1-0a");
    std::os::unix::fs::symlink(&*outside, &link).unwrap();
    sweep(&root, SystemTime::now() + MAX_AGE + Duration::from_secs(60));
    assert!(std::fs::symlink_metadata(&link).is_err());
    assert_eq!(std::fs::read(&target).unwrap(), b"x");
}
