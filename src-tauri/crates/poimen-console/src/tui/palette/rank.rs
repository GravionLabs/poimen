//! How the entries of the list and the issues are matched against the typed text.

use super::Item;
use crate::tui::fuzzy::{Kind, fuzzy_match};

/// The entries that match `query`, best first, as indices of `items` with the matched characters
/// of their labels; a scattered match is listed only when none is one of whole word starts. `recent` (keys, last used first) breaks ties of the score, so it orders the
/// whole list without a query; the order of `items` breaks the rest.
pub fn rank(items: &[Item], query: &str, recent: &[String]) -> Vec<(usize, Vec<usize>)> {
    let mut found: Vec<(Kind, f64, usize, usize, Vec<usize>)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| {
            let m = fuzzy_match(query, &item.label)?;
            let key = item.action.key();
            let age = recent.iter().position(|k| *k == key).unwrap_or(usize::MAX);
            Some((m.kind, m.score, age, i, m.positions))
        })
        .collect();
    if found.iter().any(|f| f.0 == Kind::Words) {
        found.retain(|f| f.0 == Kind::Words);
    }
    found.sort_by(|a, b| {
        b.1.total_cmp(&a.1)
            .then_with(|| (a.2, a.3).cmp(&(b.2, b.3)))
    });
    found.into_iter().map(|(.., i, p)| (i, p)).collect()
}

/// The issue search: indices of `labels` that match `query`: every whitespace-separated word of the query is a
/// case-insensitive substring of the label. An empty query matches everything. Order is kept.
pub fn filter(labels: &[String], query: &str) -> Vec<usize> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    labels
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            let l = l.to_lowercase();
            words.iter().all(|w| l.contains(w))
        })
        .map(|(i, _)| i)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::palette::Action;

    #[test]
    fn ranks_the_shared_cases_like_the_app() {
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("../../../tests/fixtures/fuzzy-cases.json")).unwrap();
        for case in cases.as_array().unwrap() {
            let query = case["query"].as_str().unwrap();
            let strings = |key: &str| -> Vec<&str> {
                let list = case[key].as_array().unwrap();
                list.iter().map(|v| v.as_str().unwrap()).collect()
            };
            let expected = strings("ranked");
            let items: Vec<Item> = expected
                .iter()
                .rev()
                .chain(&strings("rejected"))
                .map(|label| Item {
                    label: (*label).to_owned(),
                    action: Action::NewSpace,
                })
                .collect();
            let found: Vec<&str> = rank(&items, query, &[])
                .into_iter()
                .map(|(i, _)| items[i].label.as_str())
                .collect();
            assert_eq!(found, expected, "query {query}");
        }
    }
}
