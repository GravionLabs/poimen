//! The issue a space is linked to (#1478), set by `space.create` and kept with the space.

use serde::{Deserialize, Serialize};

/// The linked issue of a space: its number and the URL that opens it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpaceIssue {
    pub number: u64,
    pub url: String,
}

impl SpaceIssue {
    /// Whether it names an issue: a number above 0 and an `http(s)` URL.
    pub fn is_valid(&self) -> bool {
        self.number > 0 && (self.url.starts_with("https://") || self.url.starts_with("http://"))
    }
}
