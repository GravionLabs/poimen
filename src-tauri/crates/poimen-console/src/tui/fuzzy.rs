//! The ranking of the palette, a port of `fuzzyMatch` of the app (`src/app/core/fuzzy.ts`). Both
//! pass the cases of `tests/fixtures/fuzzy-cases.json`; change them together.

/// A match: the score (higher is better) and the matched characters (indices in `char`s).
#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    pub score: f64,
    pub positions: Vec<usize>,
}

/// Every character of `query` (whitespace aside) occurs in `text` in order, ignoring case.
/// Consecutive characters, characters at the start of a word and earlier matches score higher.
pub fn fuzzy_match(query: &str, text: &str) -> Option<Match> {
    let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
    let query: Vec<char> = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(lower)
        .collect();
    let text: Vec<char> = text.chars().map(lower).collect();
    let first = align(&query, &text, false)?;
    // Taking the first occurrence can miss the word starts (`dl`: the `l` of `deliver-log`).
    match align(&query, &text, true) {
        Some(words) if words.score > first.score => Some(words),
        _ => Some(first),
    }
}

/// One alignment: each character at its next occurrence, or, with `prefer_words`, at its next
/// word start when it cannot follow the previous one directly.
fn align(query: &[char], text: &[char], prefer_words: bool) -> Option<Match> {
    let word_start = |at: usize| at == 0 || !text[at - 1].is_ascii_alphanumeric();
    let mut score = 0.0;
    let mut from = 0;
    let mut positions: Vec<usize> = Vec::with_capacity(query.len());
    for &c in query {
        let mut at = from + text[from..].iter().position(|&t| t == c)?;
        let follows = positions.last().is_some_and(|p| p + 1 == at);
        if prefer_words
            && !follows
            && let Some(word) = (at..text.len()).find(|&i| text[i] == c && word_start(i))
        {
            at = word;
        }
        let consecutive = positions.last().is_some_and(|p| p + 1 == at);
        score += 1.0 + if consecutive { 5.0 } else { 0.0 } + if word_start(at) { 3.0 } else { 0.0 }
            - at.min(20) as f64 / 20.0;
        positions.push(at);
        from = at + 1;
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
