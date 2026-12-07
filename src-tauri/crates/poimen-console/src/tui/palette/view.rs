//! What the palette shows: the lines of the open view and their painting.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Span;
use ratatui::widgets::{Block, Borders, Clear};

use super::{Ask, MAX_ROWS, Palette, View};

/// How a matched character of a row stands out, also on the selected (reversed) row.
const HIGHLIGHT: Modifier = Modifier::BOLD.union(Modifier::UNDERLINED);

/// The lines the dialog shows: a title line, an input line (empty when there is none) and the
/// rows with the selected one's index.
pub struct Lines {
    pub title: String,
    pub input: Option<String>,
    pub rows: Vec<String>,
    /// The matched characters (indices in `char`s) per row; empty when nothing is highlighted.
    pub matched: Vec<Vec<usize>>,
    pub selected: usize,
}

impl Palette {
    pub fn lines(&self) -> Lines {
        let rows = |v: Vec<String>, selected: usize| (v, selected);
        let mut matched = Vec::new();
        let (title, input, (rows, selected)) = match &self.view {
            View::List => {
                let (labels, positions) = self
                    .ranked()
                    .into_iter()
                    .map(|(i, positions)| (self.items[i].label.clone(), positions))
                    .unzip();
                matched = positions;
                (
                    "Command palette".to_owned(),
                    Some(self.query.clone()),
                    rows(labels, self.selected),
                )
            }
            View::Input {
                ask,
                text,
                completions,
                chosen,
                ..
            } => (
                match ask {
                    Ask::NewSpace => "New space: directory (Tab completes)",
                    Ask::RenameSpace => "Rename space",
                    Ask::RenameTerminal => "Rename terminal",
                }
                .to_owned(),
                Some(text.clone()),
                rows(completions.clone(), *chosen),
            ),
            View::Confirm { text, .. } => (text.clone(), None, rows(Vec::new(), 0)),
            View::Trust(p) => {
                // The directory is a row: in the title a long one would cut off the keys.
                let mut v = vec![p.root.clone(), format!("hash {}", p.hash)];
                v.extend(p.commands.iter().cloned());
                (
                    "Trust? It runs these commands. [t] trust  [w] without commands  [Esc] cancel"
                        .to_owned(),
                    None,
                    rows(v, usize::MAX),
                )
            }
            View::Busy(text) => (text.clone(), None, rows(Vec::new(), 0)),
            View::Issues {
                all,
                query,
                selected,
                ..
            } => {
                let found = Self::issue_matches(all, query);
                let list = found
                    .iter()
                    .map(|&i| {
                        let it = &all[i];
                        match &it.level {
                            Some(l) => format!("#{} [{l}] {}", it.number, it.title),
                            None => format!("#{} {}", it.number, it.title),
                        }
                    })
                    .collect();
                (
                    format!("Start task: issue ({} open)", all.len()),
                    Some(query.clone()),
                    rows(list, *selected),
                )
            }
            View::Modes {
                issue,
                modes,
                selected,
            } => (
                format!("Start task #{}: mode", issue.nr),
                None,
                rows(modes.clone(), *selected),
            ),
        };
        Lines {
            title,
            input,
            rows,
            matched,
            selected,
        }
    }
}

/// Paints the dialog over `area` (the whole window).
pub fn draw(f: &mut Frame, area: Rect, palette: &Palette) {
    let lines = palette.lines();
    let width = area.width.saturating_sub(4).clamp(1, 90);
    let shown = lines.rows.len().min(MAX_ROWS);
    let body = u16::try_from(shown).unwrap_or(0) + u16::from(lines.input.is_some());
    let height = (body + 3).min(area.height);
    let rect = Rect::new(
        area.x + area.width.saturating_sub(width) / 2,
        area.y + area.height.saturating_sub(height) / 4,
        width.min(area.width),
        height,
    );
    f.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan))
        .title(lines.title.clone());
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    let buf = f.buffer_mut();
    let mut y = inner.y;
    if let Some(input) = &lines.input {
        buf.set_stringn(
            inner.x,
            y,
            format!("> {input}"),
            usize::from(inner.width),
            Style::default(),
        );
        f.set_cursor_position((
            inner
                .x
                .saturating_add(u16::try_from(input.chars().count() + 2).unwrap_or(u16::MAX))
                .min(inner.right().saturating_sub(1)),
            y,
        ));
        y += 1;
    }
    let buf = f.buffer_mut();
    // Keep the selected row in view.
    let first = lines.selected.saturating_sub(shown.saturating_sub(1));
    let first = if lines.selected == usize::MAX {
        0
    } else {
        first
    };
    for (i, row) in lines.rows.iter().enumerate().skip(first).take(shown) {
        if y >= inner.bottom() {
            break;
        }
        let style = if i == lines.selected {
            Style::default().add_modifier(Modifier::REVERSED)
        } else {
            Style::default()
        };
        buf.set_style(Rect::new(inner.x, y, inner.width, 1), style);
        buf.set_stringn(inner.x, y, row, usize::from(inner.width), style);
        for (n, (at, c)) in row.char_indices().enumerate() {
            if !lines.matched.get(i).is_some_and(|m| m.contains(&n)) {
                continue;
            }
            // The cell of the character: wide characters before it take two.
            let x = usize::from(inner.x) + Span::raw(&row[..at]).width();
            let width = Span::raw(&row[at..at + c.len_utf8()]).width();
            if x + width <= usize::from(inner.right()) {
                let x = u16::try_from(x).unwrap_or(u16::MAX);
                buf[(x, y)].set_style(style.add_modifier(HIGHLIGHT));
            }
        }
        y += 1;
    }
}
