//! The parser of the user `config.json`: JSON with `//` and `/* */` comments. Every reader of
//! the file uses it. Trailing commas and other JSON5 syntax stay errors.

use std::borrow::Cow;

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::settings::skip_string;

/// `text` with every comment replaced by spaces. Line breaks stay and the length does not
/// change, so a parse error names the line and column of the original file. An unterminated
/// block comment stays, so the parse fails there.
pub fn without_comments(text: &str) -> Cow<'_, str> {
    let b = text.as_bytes();
    let mut out = String::new();
    let (mut i, mut last) = (0, 0);
    while i < b.len() {
        match b[i] {
            b'"' => i = skip_string(b, i),
            b'/' if matches!(b.get(i + 1), Some(b'/' | b'*')) => {
                let line = b[i + 1] == b'/';
                let end = if line {
                    text[i..].find('\n').map(|n| i + n)
                } else {
                    text[i + 2..].find("*/").map(|n| i + 2 + n + 2)
                };
                let end = match end {
                    Some(end) => end,
                    None if line => text.len(),
                    None => break,
                };
                out.push_str(&text[last..i]);
                out.extend(b[i..end].iter().map(|&c| match c {
                    b'\n' => '\n',
                    b'\r' => '\r',
                    _ => ' ',
                }));
                (i, last) = (end, end);
            }
            _ => i += 1,
        }
    }
    if last == 0 {
        return Cow::Borrowed(text);
    }
    out.push_str(&text[last..]);
    Cow::Owned(out)
}

/// `serde_json::from_str` of a text that may hold comments.
pub fn from_str<T: DeserializeOwned>(text: &str) -> serde_json::Result<T> {
    serde_json::from_str(&without_comments(text))
}

/// The JSON value `text` starts with, comments inside it allowed; what follows it is not read.
/// `None` when it is not valid.
pub fn leading_value(text: &str) -> Option<Value> {
    serde_json::Deserializer::from_str(&without_comments(text))
        .into_iter::<Value>()
        .next()?
        .ok()
}

#[cfg(test)]
#[path = "jsonc_tests.rs"]
mod tests;
