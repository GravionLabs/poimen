//! Params and result of `file.write` (#1013, protocol 16): a file of the client's machine written
//! into the server's own cache directory, in chunks over one or more requests.

use serde::{Deserialize, Serialize};

/// The largest file `file.write` takes, the limit of a pasted image.
pub const FILE_WRITE_MAX_BYTES: u64 = 20 * 1024 * 1024;
/// The largest chunk (decoded) of one `file.write`.
pub const FILE_WRITE_MAX_CHUNK: usize = 1024 * 1024;

/// Params of `file.write`: one chunk of the file `name`. The first chunk has no `upload`; the
/// following ones carry the `upload` of its answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileWrite {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload: Option<String>,
    /// The file name alone: the server builds the path and refuses a name with a separator.
    pub name: String,
    /// The size of the whole file in bytes.
    pub size: u64,
    /// Where `data` starts in the file: the bytes the server has so far.
    pub offset: u64,
    /// The bytes of the chunk, base64.
    pub data: String,
}

/// Result of `file.write`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileWriteResult {
    pub upload: String,
    /// The bytes the server has of the file.
    pub received: u64,
    /// The path on the server's machine, once the whole file is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{from_value, json, to_value};

    #[test]
    fn the_first_chunk_has_no_upload() {
        let wire = json!({"name": "a.png", "size": 3, "offset": 0, "data": "YWJj"});
        let first = FileWrite {
            upload: None,
            name: "a.png".into(),
            size: 3,
            offset: 0,
            data: "YWJj".into(),
        };
        assert_eq!(from_value::<FileWrite>(wire.clone()).unwrap(), first);
        assert_eq!(to_value(&first).unwrap(), wire);
    }

    #[test]
    fn a_later_chunk_names_its_upload() {
        let wire = json!({"upload": "f1-0a", "name": "a", "size": 9, "offset": 6, "data": "YWJj"});
        let chunk: FileWrite = from_value(wire).unwrap();
        assert_eq!(chunk.upload.as_deref(), Some("f1-0a"));
        assert_eq!(chunk.offset, 6);
    }

    #[test]
    fn a_chunk_without_its_size_or_with_a_negative_offset_is_refused() {
        assert!(from_value::<FileWrite>(json!({"name": "a", "offset": 0, "data": ""})).is_err());
        let negative = json!({"name": "a", "size": 1, "offset": -1, "data": ""});
        assert!(from_value::<FileWrite>(negative).is_err());
    }

    #[test]
    fn the_result_has_a_path_only_when_the_file_is_complete() {
        let part: FileWriteResult = from_value(json!({"upload": "f1-0a", "received": 3})).unwrap();
        assert_eq!(part.path, None);
        let done: FileWriteResult =
            from_value(json!({"upload": "f1-0a", "received": 9, "path": "/s/a"})).unwrap();
        assert_eq!(done.path.as_deref(), Some("/s/a"));
    }
}
