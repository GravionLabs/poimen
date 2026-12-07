//! The ranking of the palette, a port of `fuzzyMatch` of the app (`src/app/core/fuzzy.ts`). Both
//! pass the cases of `tests/fixtures/fuzzy-cases.json`; change them together.

/// A match: the score (higher is better) and the matched characters (indices in `char`s).
#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    pub score: f64,
    pub positions: Vec<usize>,
}

/// More than characters and positions can add up to, so that the kind of match ranks first.
const TIER: f64 = 1000.0;

/// Every character of `query` (whitespace aside) occurs in `text` in order, ignoring case.
/// A prefix of the text or of a word ranks above runs that all start a word, and those above
/// scattered characters. Within one kind, consecutive characters, characters at the start of a
/// word and earlier matches score higher.
pub fn fuzzy_match(query: &str, text: &str) -> Option<Match> {
    let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
    let query: Vec<char> = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(lower)
        .collect();
    let text: Vec<char> = text.chars().map(lower).collect();
    if query.is_empty() {
        return Some(Match {
            score: 0.0,
            positions: Vec::new(),
        });
    }
    let tier = |m: Match, tier: f64| Match {
        score: m.score + tier * TIER,
        ..m
    };
    if let Some(m) = word_prefix(&query, &text) {
        return Some(tier(m, 2.0));
    }
    match align(&query, &text, true) {
        Some(m) => Some(tier(m, 1.0)),
        None => align(&query, &text, false),
    }
}

fn word_start(text: &[char], at: usize) -> bool {
    at == 0 || !text[at - 1].is_ascii_alphanumeric()
}

/// What one matched character adds to the score, aside from following the previous one.
fn worth(text: &[char], at: usize) -> f64 {
    let word = if word_start(text, at) { 3.0 } else { 0.0 };
    1.0 + word - at.min(20) as f64 / 20.0
}

/// The whole query in one piece at the first word that starts with it.
fn word_prefix(query: &[char], text: &[char]) -> Option<Match> {
    let at = (0..text.len()).find(|&i| word_start(text, i) && text[i..].starts_with(query))?;
    let positions: Vec<usize> = (at..at + query.len()).collect();
    let score =
        positions.iter().map(|&p| worth(text, p)).sum::<f64>() + 5.0 * (query.len() - 1) as f64;
    Some(Match { score, positions })
}

/// The best scoring alignment; with `words_only`, every run of characters starts a word.
fn align(query: &[char], text: &[char], words_only: bool) -> Option<Match> {
    // `rows[i][at]`: the best score with `query[i]` at `at`, and where `query[i - 1]` is then.
    let mut rows: Vec<Vec<Option<(f64, usize)>>> = Vec::with_capacity(query.len());
    for &c in query {
        let previous = rows.last();
        let mut row = vec![None; text.len()];
        // The best of the previous row that leaves a gap before `at`.
        let mut gap: Option<(f64, usize)> = None;
        for at in 0..text.len() {
            if let (Some(previous), Some(k)) = (previous, at.checked_sub(2))
                && let Some((score, _)) = previous[k]
                && gap.is_none_or(|(best, _)| score > best)
            {
                gap = Some((score, k));
            }
            if text[at] != c {
                continue;
            }
            let may_start = !words_only || word_start(text, at);
            let from = match previous {
                None => may_start.then_some((0.0, 0)),
                Some(previous) => {
                    let next = at
                        .checked_sub(1)
                        .and_then(|k| previous[k].map(|(score, _)| (score + 5.0, k)));
                    match (next, gap.filter(|_| may_start)) {
                        (Some(n), Some(g)) if g.0 > n.0 => Some(g),
                        (n, g) => n.or(g),
                    }
                }
            };
            row[at] = from.map(|(score, k)| (score + worth(text, at), k));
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
    Some(Match { score, positions })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_in_order_ignoring_case_and_spaces() {
        assert_eq!(
            fuzzy_match("NTm", "New Terminal").map(|m| m.positions),
            Some(vec![0, 4, 7])
        );
        assert!(fuzzy_match("new t", "new terminal").is_some());
        assert_eq!(fuzzy_match("mt", "Terminal"), None);
        assert_eq!(
            fuzzy_match("  ", "x"),
            Some(Match {
                score: 0.0,
                positions: vec![]
            })
        );
    }

    #[test]
    fn ranks_the_shared_cases_like_the_app() {
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/fuzzy-cases.json")).unwrap();
        for case in cases.as_array().unwrap() {
            let query = case["query"].as_str().unwrap();
            let strings = |key: &str| -> Vec<&str> {
                let list = case[key].as_array().unwrap();
                list.iter().map(|v| v.as_str().unwrap()).collect()
            };
            let expected = strings("ranked");
            let mut found: Vec<(f64, &str)> = expected
                .iter()
                .rev()
                .chain(&strings("rejected"))
                .filter_map(|l| fuzzy_match(query, l).map(|m| (m.score, *l)))
                .collect();
            found.sort_by(|a, b| b.0.total_cmp(&a.0));
            let found: Vec<&str> = found.into_iter().map(|(_, l)| l).collect();
            assert_eq!(found, expected, "query {query}");
        }
    }
}
