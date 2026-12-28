//! The matching of the palette, a port of `hxFuzzyMatch` of `@gravionlabs/helix-ui`, which the app
//! uses; `super::palette::rank` is the port of `hxFuzzyRank`. Both pass the cases of
//! `tests/fixtures/fuzzy-cases.json`; a change of the matching in Helix is ported here.

use std::collections::HashSet;

/// How the matched characters lie in the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Every run of matched characters starts a word.
    Words,
    /// At least one run starts inside a word: mostly chance, so a list shows such a match only
    /// when nothing matches better.
    Scattered,
}

/// A match: the score (higher is better) and the matched characters (indices in `char`s).
#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    pub score: f64,
    pub kind: Kind,
    pub positions: Vec<usize>,
}

const WORDS_TIER: f64 = 1e6;
const ORDER_TIER: f64 = 1e5;
/// A longer gap between two runs costs as much as this one.
const MAX_GAP: usize = 10;

/// The words of `query` occur in `text` character by character, ignoring case: in the order typed,
/// or each one anywhere when that starts words and the typed order does not. Runs that all start a
/// word rank above scattered characters, and the typed order above any other.
pub fn fuzzy_match(query: &str, text: &str) -> Option<Match> {
    let query = fold(query);
    let text = fold(text);
    let words: Vec<Vec<char>> = query
        .iter()
        .collect::<String>()
        .split_whitespace()
        .map(|w| w.chars().collect())
        .collect();
    if words.is_empty() {
        return Some(Match {
            score: 0.0,
            kind: Kind::Words,
            positions: Vec::new(),
        });
    }
    let joined: Vec<char> = words.concat();
    let mut found = find(&joined, &text, &HashSet::new());
    let mut in_order = found.is_some();
    if words.len() > 1
        && found.as_ref().is_none_or(|m| m.kind != Kind::Words)
        && let Some(other) = find_in_any_order(&words, &text)
        && (found.is_none() || other.kind == Kind::Words)
    {
        found = Some(other);
        in_order = false;
    }
    let mut found = found?;
    // Helix counts the length in UTF-16 units.
    let length: usize = text.iter().map(|c| c.len_utf16()).sum();
    found.score -= length as f64 * 0.01;
    if found.kind == Kind::Words {
        found.score += WORDS_TIER;
    }
    if in_order {
        found.score += ORDER_TIER;
        let phrase = words.join(&' ');
        if text == joined || text == phrase {
            found.score += 50.0;
        } else if text.starts_with(&joined) || text.starts_with(&phrase) {
            found.score += 20.0;
        }
    }
    Some(found)
}

/// The characters of `value` in lower case, or as they are when lowering would add characters:
/// the positions of a match are those of the text shown.
fn fold(value: &str) -> Vec<char> {
    let lower: Vec<char> = value.to_lowercase().chars().collect();
    if lower.len() == value.chars().count() {
        lower
    } else {
        value.chars().collect()
    }
}

fn word_start(text: &[char], at: usize) -> bool {
    at == 0 || !text[at - 1].is_alphanumeric()
}

/// The best alignment of one `query` without the `used` characters of `text`.
fn find(query: &[char], text: &[char], used: &HashSet<usize>) -> Option<Match> {
    align(query, text, used, true).or_else(|| align(query, text, used, false))
}

/// Every word on characters of its own, the longest one first.
fn find_in_any_order(words: &[Vec<char>], text: &[char]) -> Option<Match> {
    let mut longest_first: Vec<&Vec<char>> = words.iter().collect();
    longest_first.sort_by_key(|w| std::cmp::Reverse(w.len()));
    let mut used = HashSet::new();
    let mut score = 0.0;
    let mut kind = Kind::Words;
    for word in longest_first {
        let found = find(word, text, &used)?;
        score += found.score;
        if found.kind == Kind::Scattered {
            kind = Kind::Scattered;
        }
        used.extend(found.positions);
    }
    let mut positions: Vec<usize> = used.into_iter().collect();
    positions.sort_unstable();
    Some(Match {
        score,
        kind,
        positions,
    })
}

/// The best scoring alignment; with `words_only`, every run of characters starts a word.
fn align(query: &[char], text: &[char], used: &HashSet<usize>, words_only: bool) -> Option<Match> {
    // `rows[i][at]`: the best score with `query[i]` at `at`, and where `query[i - 1]` is then.
    let mut rows: Vec<Vec<Option<(f64, usize)>>> = Vec::with_capacity(query.len());
    for &c in query {
        let previous = rows.last();
        let mut row = vec![None; text.len()];
        // The best of the previous row that is more than `MAX_GAP` before `at`.
        let mut far: Option<(f64, usize)> = None;
        for at in 0..text.len() {
            if let (Some(previous), Some(k)) = (previous, at.checked_sub(MAX_GAP + 2))
                && let Some((score, _)) = previous[k]
                && far.is_none_or(|(best, _)| score > best)
            {
                far = Some((score, k));
            }
            if text[at] != c || used.contains(&at) {
                continue;
            }
            let starts = word_start(text, at);
            let may_start = !words_only || starts;
            let best = match previous {
                None => may_start.then_some((0.0, 0)),
                Some(previous) => {
                    let cell = |gap: usize| {
                        let k = at.checked_sub(gap + 1)?;
                        previous[k].map(|(score, _)| (score, k))
                    };
                    let mut best = cell(0).map(|(score, k)| (score + 5.0, k));
                    if may_start {
                        let far = far.map(|(score, k)| (score - MAX_GAP as f64 / 2.0, k));
                        let near = (1..=MAX_GAP).filter_map(|gap| {
                            cell(gap).map(|(score, k)| (score - gap as f64 / 2.0, k))
                        });
                        for other in far.into_iter().chain(near) {
                            if best.is_none_or(|(score, _)| other.0 > score) {
                                best = Some(other);
                            }
                        }
                    }
                    best
                }
            };
            let first = if at == 0 { 10.0 } else { 0.0 };
            let word = if starts { 8.0 } else { 0.0 };
            row[at] = best.map(|(score, k)| (score + 1.0 + first + word, k));
        }
        rows.push(row);
    }
    let mut end: Option<(f64, usize)> = None;
    for (at, cell) in rows.last()?.iter().enumerate() {
        if let Some((score, _)) = *cell
            && end.is_none_or(|(best, _)| score > best)
        {
            end = Some((score, at));
        }
    }
    let (score, mut at) = end?;
    let mut positions = vec![0; query.len()];
    for (i, row) in rows.iter().enumerate().rev() {
        positions[i] = at;
        at = row[at]?.1;
    }
    Some(Match {
        score,
        kind: if words_only {
            Kind::Words
        } else {
            Kind::Scattered
        },
        positions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matched(query: &str, text: &str) -> Option<(Kind, Vec<usize>)> {
        fuzzy_match(query, text).map(|m| (m.kind, m.positions))
    }

    #[test]
    fn matches_ignoring_case_and_tells_the_kind() {
        assert_eq!(
            matched("NTer", "New Terminal"),
            Some((Kind::Words, vec![0, 4, 5, 6]))
        );
        assert_eq!(
            matched("atal", "catalog"),
            Some((Kind::Scattered, vec![1, 2, 3, 4]))
        );
        assert_eq!(matched("mt", "Terminal"), None);
        assert_eq!(matched("  ", "x"), Some((Kind::Words, vec![])));
    }

    #[test]
    fn finds_words_in_any_order_on_characters_of_their_own() {
        assert_eq!(
            matched("tab close", "Close Tab"),
            Some((Kind::Words, vec![0, 1, 2, 3, 4, 6, 7, 8]))
        );
        assert_eq!(matched("tab tab", "Close Tab"), None);
    }

    #[test]
    fn keeps_the_case_when_lowering_would_move_the_positions() {
        assert_eq!(matched("x", "İx"), Some((Kind::Scattered, vec![1])));
        assert_eq!(
            matched("öf", "Über Öffnen"),
            Some((Kind::Words, vec![5, 6]))
        );
    }
}
