//! The review comments and reviews of a watched pull request: what a poll reads of them, which
//! are new and whether they make `review` due. The ids of the last read are stored, not a highest
//! one: a review gets its id when it is started and shows when it is submitted, so a later one
//! can have a lower id than one already seen.

use std::collections::HashSet;

use poimen_core::github::GhError;
use poimen_core::pr_watch::counts;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::StoredPrWatch;
use crate::scheduler::conditional::Reader;
use crate::scheduler::github::{MAX_PAGES, PAGE, id_of, items};

/// What `server.json` keeps of the reviews of a watch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Stored {
    /// The first read after the switch was stored: ids that are not stored are new.
    #[serde(default)]
    read: bool,
    /// The ids of the review comments of the last read.
    #[serde(default)]
    comments: Vec<u64>,
    /// The ids of the submitted reviews of the last read.
    #[serde(default)]
    reviews: Vec<u64>,
    /// There is something to tell the agent that was not prompted.
    #[serde(default)]
    pub(super) due: bool,
}

impl Stored {
    pub(super) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Takes over a complete read: the first only stores the ids, a later one makes the review
    /// due when an id that counts is new.
    pub(super) fn take(&mut self, read: Read) {
        if self.read {
            self.due |=
                read.comments.any_new(&self.comments) || read.reviews.any_new(&self.reviews);
        }
        self.read = true;
        self.comments = read.comments.ids;
        self.reviews = read.reviews.ids;
    }
}

/// The entries of one list: all their ids and those whose entry counts.
#[derive(Default)]
struct Entries {
    ids: Vec<u64>,
    counting: Vec<u64>,
}

impl Entries {
    fn any_new(&self, stored: &[u64]) -> bool {
        let stored: HashSet<_> = stored.iter().collect();
        self.counting.iter().any(|id| !stored.contains(id))
    }
}

/// One complete read.
pub(super) struct Read {
    comments: Entries,
    reviews: Entries,
}

/// All entries of the list at `path`, which has a query: further pages while one is full, at most
/// [`MAX_PAGES`].
fn pages(reader: &Reader, host: &str, path: &str) -> Result<Vec<Value>, GhError> {
    let mut all = Vec::new();
    for page in 1..=MAX_PAGES {
        let path = match page {
            1 => path.to_owned(),
            _ => format!("{path}&page={page}"),
        };
        let body = reader.get(host, path)?;
        let list = items(Some(&body))?;
        all.extend_from_slice(list);
        if list.len() < PAGE {
            break;
        }
    }
    Ok(all)
}

/// The review comments and reviews of the pull request of `watch`, judged by their authors.
pub(super) fn read(reader: &Reader, watch: &StoredPrWatch) -> Result<Read, GhError> {
    let pull = format!("repos/{}/pulls/{}", watch.repo, watch.number);
    let host = &watch.host;
    let comments = pages(
        reader,
        host,
        &format!("{pull}/comments?sort=created&direction=desc&per_page={PAGE}"),
    )?;
    let reviews = pages(reader, host, &format!("{pull}/reviews?per_page={PAGE}"))?;
    let user = reader.get(host, "user".to_owned())?;
    let own = (user["login"].as_str())
        .filter(|login| !login.is_empty())
        .ok_or_else(|| GhError::Other {
            message: "the login of gh is unknown".into(),
        })?;
    let mut read = Read {
        comments: Entries::default(),
        reviews: Entries::default(),
    };
    for comment in &comments {
        let Some(id) = id_of(comment) else { continue };
        read.comments.ids.push(id);
        if counts(comment, own) {
            read.comments.counting.push(id);
        }
    }
    for review in &reviews {
        // Not submitted yet: neither counted nor stored, so it counts once it is.
        let Some(id) = id_of(review).filter(|_| review["state"] != "PENDING") else {
            continue;
        };
        read.reviews.ids.push(id);
        let tells = matches!(
            review["state"].as_str(),
            Some("CHANGES_REQUESTED" | "COMMENTED")
        );
        if tells && counts(review, own) {
            read.reviews.counting.push(id);
        }
    }
    Ok(read)
}
