//! The ids of the child records of OSC 7501 `id=` (#684).

/// Most child records a terminal keeps; the least recently updated one goes first.
pub const MAX_CHILD_RECORDS: usize = 256;
/// Longest `id` of a child record, in bytes.
pub const MAX_RECORD_ID: usize = 128;
/// Most levels (segments) of an `id`.
pub const MAX_RECORD_DEPTH: usize = 8;

/// Whether `id` is a valid child record id: 1 to 8 segments split by `/`, each 1 to 32 of
/// `[A-Za-z0-9_.+-]`, at most 128 bytes in all.
pub fn valid_record_id(id: &str) -> bool {
    id.len() <= MAX_RECORD_ID
        && id.split('/').count() <= MAX_RECORD_DEPTH
        && id.split('/').all(|s| {
            (1..=32).contains(&s.len())
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'+' | b'-'))
        })
}
