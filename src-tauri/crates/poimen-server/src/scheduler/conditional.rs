//! The conditional reads of the GitHub pollers (#2288): the ETag and body of an answer are kept
//! in memory only, because the answers have bodies of issues, which stay off the disk. Every read
//! asks GitHub; an unchanged one (304) is served from memory and costs nothing of the rate limit.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use poimen_core::github::{Client, GhError};
use poimen_core::github_conditional::Conditional;
use serde_json::Value;

use super::DAY_MS;
use super::github::Gh;
use crate::lock;

/// The most answers kept; the one read longest ago goes first.
const MAX_ENTRIES: usize = 256;

#[derive(Debug, Clone)]
struct Entry {
    etag: String,
    body: Value,
    /// When it was last read, by the clock of the scheduler.
    read_ms: u64,
}

/// The answers kept by host and path, shared by all polls.
#[derive(Debug, Clone, Default)]
pub(super) struct Answers(Arc<Mutex<HashMap<(String, String), Entry>>>);

impl Answers {
    /// The answer of `key`; entries not read for a day are dropped.
    fn take(&self, key: &(String, String), now: u64) -> Option<Entry> {
        let mut map = lock(&self.0);
        map.retain(|_, e| now.saturating_sub(e.read_ms) < DAY_MS);
        map.remove(key)
    }

    fn keep(&self, key: (String, String), entry: Entry) {
        let mut map = lock(&self.0);
        if map.len() >= MAX_ENTRIES {
            let oldest = map.iter().min_by_key(|(_, e)| e.read_ms);
            if let Some(oldest) = oldest.map(|(k, _)| k.clone()) {
                map.remove(&oldest);
            }
        }
        map.insert(key, entry);
    }
}

/// The reads of one poll.
pub(super) struct Reader {
    client: Client<Gh>,
    answers: Answers,
    now: u64,
}

impl Reader {
    pub(super) fn new(gh: Gh, answers: Answers, now: u64) -> Self {
        // No cache directory: only reads that touch none are used.
        let client = Client::new(gh, PathBuf::new());
        Self {
            client,
            answers,
            now,
        }
    }

    pub(super) fn get(&self, host: &str, path: String) -> Result<Value, GhError> {
        let key = (host.to_owned(), path);
        let kept = self.answers.take(&key, self.now);
        let etag = kept.as_ref().map(|e| e.etag.as_str());
        let mut answer = self.client.read_conditional(host, &key.1, etag);
        // A 304 without a kept body says nothing: ask again.
        if kept.is_none() && matches!(answer, Ok(Conditional::NotModified)) {
            answer = self.client.read_conditional(host, &key.1, None);
        }
        let (etag, body) = match answer {
            Ok(Conditional::Modified { etag, body }) => {
                let body: Value = serde_json::from_str(&body).map_err(|e| GhError::Other {
                    message: format!("the answer cannot be read: {e}"),
                })?;
                (etag, body)
            }
            Ok(Conditional::NotModified) => match kept {
                Some(entry) => (Some(entry.etag), entry.body),
                None => {
                    return Err(GhError::Other {
                        message: "304 without a kept answer".into(),
                    });
                }
            },
            Err(error) => {
                // What is kept stays good for the next poll.
                if let Some(entry) = kept {
                    self.answers.keep(key, entry);
                }
                return Err(error);
            }
        };
        if let Some(etag) = etag {
            let entry = Entry {
                etag,
                body: body.clone(),
                read_ms: self.now,
            };
            self.answers.keep(key, entry);
        }
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::time::Duration;

    use poimen_core::github::{Output, Runner};

    use super::*;

    /// Answers 200 with an ETag, or 304 to a matching `If-None-Match`; records the ETag sent.
    #[derive(Default, Clone)]
    struct Fake(Arc<Mutex<Vec<Option<String>>>>);

    impl Runner for Fake {
        fn gh(&self, args: &[String]) -> io::Result<Output> {
            let sent = args.iter().find_map(|a| a.strip_prefix("If-None-Match: "));
            lock(&self.0).push(sent.map(str::to_owned));
            let (code, stdout) = match sent {
                Some(_) => (1, "HTTP/2.0 304 Not Modified\r\n\r\n".to_owned()),
                None => (0, "HTTP/2.0 200 OK\r\nEtag: e\r\n\r\n[1]".to_owned()),
            };
            Ok(Output {
                code: Some(code),
                stdout,
                stderr: String::new(),
            })
        }

        fn now(&self) -> Duration {
            Duration::ZERO
        }
    }

    /// Whether a read of `path` at `now` sent an ETag.
    fn conditional(fake: &Fake, answers: &Answers, path: &str, now: u64) -> bool {
        let reader = Reader::new(Gh(Arc::new(fake.clone())), answers.clone(), now);
        let body = reader.get("github.com", path.to_owned()).unwrap();
        assert_eq!(body, serde_json::json!([1]));
        lock(&fake.0).last().unwrap().is_some()
    }

    #[test]
    fn an_answer_not_read_for_a_day_is_dropped() {
        let (fake, answers) = (Fake::default(), Answers::default());
        assert!(!conditional(&fake, &answers, "a", 0));
        assert!(conditional(&fake, &answers, "a", DAY_MS - 1));
        // The read above counts: the day starts again.
        assert!(conditional(&fake, &answers, "a", 2 * DAY_MS - 2));
        assert!(!conditional(&fake, &answers, "a", 3 * DAY_MS - 2));
    }

    #[test]
    fn the_answer_read_longest_ago_makes_room() {
        let (fake, answers) = (Fake::default(), Answers::default());
        for i in 0..=MAX_ENTRIES {
            conditional(&fake, &answers, &format!("p{i}"), i as u64);
        }
        assert_eq!(lock(&answers.0).len(), MAX_ENTRIES);
        let now = MAX_ENTRIES as u64 + 1;
        assert!(conditional(&fake, &answers, "p1", now));
        assert!(!conditional(&fake, &answers, "p0", now));
    }

    /// 304 to the first call, whatever it sent.
    #[derive(Clone, Default)]
    struct Unasked(Fake);

    impl Runner for Unasked {
        fn gh(&self, args: &[String]) -> io::Result<Output> {
            let first = lock(&self.0.0).is_empty();
            let mut out = self.0.gh(args)?;
            if first {
                out.stdout = "HTTP/2.0 304 Not Modified\r\n\r\n".to_owned();
            }
            Ok(out)
        }

        fn now(&self) -> Duration {
            Duration::ZERO
        }
    }

    #[test]
    fn a_304_without_a_kept_answer_is_read_again() {
        let fake = Unasked::default();
        let reader = Reader::new(Gh(Arc::new(fake.clone())), Answers::default(), 0);
        let body = reader.get("github.com", "a".to_owned()).unwrap();
        assert_eq!(body, serde_json::json!([1]));
        assert_eq!(*lock(&fake.0.0), [None, None]);
    }

    #[test]
    fn hosts_do_not_share_an_answer() {
        let (fake, answers) = (Fake::default(), Answers::default());
        assert!(!conditional(&fake, &answers, "a", 0));
        let reader = Reader::new(Gh(Arc::new(fake.clone())), answers, 0);
        reader.get("ghe.example", "a".to_owned()).unwrap();
        assert_eq!(lock(&fake.0).last(), Some(&None));
    }
}
