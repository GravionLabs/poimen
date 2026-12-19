//! A conditional REST read that touches no cache: the caller keeps the ETag and the body.

use crate::github::{Client, GhError, Runner, split_response};

/// The answer of a conditional read.
#[derive(Debug, PartialEq, Eq)]
pub enum Conditional {
    /// 304: the body the ETag belongs to still holds. GitHub does not count such a read against
    /// the rate limit.
    NotModified,
    Modified {
        etag: Option<String>,
        body: String,
    },
}

impl<R: Runner> Client<R> {
    /// `GET path` through `gh api`, with `If-None-Match` when `etag` is given. Always asks GitHub,
    /// never reads or writes a cache.
    pub fn read_conditional(
        &self,
        host: &str,
        path: &str,
        etag: Option<&str>,
    ) -> Result<Conditional, GhError> {
        // A path starting with `-` would be read by `gh` as a flag.
        if path.starts_with('-') {
            return Err(GhError::Other {
                message: "invalid API path".into(),
            });
        }
        let mut args: Vec<String> = vec!["api".into(), "--include".into()];
        if let Some(etag) = etag {
            args.push("-H".into());
            args.push(format!("If-None-Match: {etag}"));
        }
        args.push(path.to_owned());
        let out = self.run(host, &args)?;
        let response = split_response(&out.stdout);
        let status = response.as_ref().map(|r| r.status);
        // `gh` exits non-zero on 304, so the status decides and not the exit code.
        match (status, response) {
            (Some(304), _) => Ok(Conditional::NotModified),
            (Some(200..=299), Some(r)) => Ok(Conditional::Modified {
                etag: r.header("etag").map(str::to_owned),
                body: r.body,
            }),
            (status, response) => Err(self.classify(host, status, response.as_ref(), &out.stderr)),
        }
    }
}
