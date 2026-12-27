//! How the entries of the list and the issues are matched against the typed text.

use super::Item;
use crate::tui::fuzzy::fuzzy_match;

/// The entries that match `query`, best first, as indices of `items` with the matched characters
/// of their labels. `recent` (keys, last used first) breaks ties of the score, so it orders the
/// whole list without a query; the order of `items` breaks the rest.
pub fn rank(items: &[Item], query: &str, recent: &[String]) -> Vec<(usize, Vec<usize>)> {
    let mut found: Vec<(f64, usize, usize, Vec<usize>)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| {
            let m = fuzzy_match(query, &item.label)?;
            let key = item.action.key();
            let age = recent.iter().position(|k| *k == key).unwrap_or(usize::MAX);
            Some((m.score, age, i, m.positions))
        })
        .collect();
    found.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then_with(|| (a.1, a.2).cmp(&(b.1, b.2)))
    });
    found.into_iter().map(|(_, _, i, p)| (i, p)).collect()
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
