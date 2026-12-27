//! Reading the marker file a setup answers a hold through ([`super`]).

use std::io;
use std::path::Path;
use std::time::Duration;

/// Longest a held command waits for the setup to end, counted from the start of the hold.
pub(super) const SETUP_WAIT: Duration = Duration::from_secs(30 * 60);

/// What the setup answered: the text of the marker, `timeout` once [`SETUP_WAIT`] passed without
/// one, `None` while neither.
pub(super) fn answer(marker: &Path, waited: Duration) -> io::Result<Option<String>> {
    match std::fs::read_to_string(marker) {
        Ok(text) if !text.trim().is_empty() => return Ok(Some(text.trim().to_owned())),
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    Ok((waited >= SETUP_WAIT).then(|| "timeout".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    #[test]
    fn a_marker_that_is_not_there_or_empty_waits_until_the_time_passed() {
        let dir = TestDir::new("held-marker");
        let marker = dir.join("marker");
        let timeout = Some("timeout".to_owned());
        assert_eq!(answer(&marker, Duration::ZERO).unwrap(), None);
        assert_eq!(answer(&marker, SETUP_WAIT).unwrap(), timeout);
        std::fs::write(&marker, "").unwrap();
        assert_eq!(answer(&marker, Duration::ZERO).unwrap(), None);
        std::fs::write(&marker, "ok\n").unwrap();
        // The answer of a setup counts also when the time passed meanwhile.
        assert_eq!(answer(&marker, SETUP_WAIT).unwrap(), Some("ok".to_owned()));
    }

    #[test]
    fn a_marker_that_cannot_be_read_is_an_error() {
        let dir = TestDir::new("held-unreadable");
        let marker = dir.join("marker");
        std::fs::create_dir(&marker).unwrap();
        assert!(answer(&marker, Duration::ZERO).is_err());
    }
}
