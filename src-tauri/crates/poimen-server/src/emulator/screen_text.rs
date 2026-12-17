//! The text of the visible screen (split from `emulator.rs`): what `agent.answer` reads to check
//! that a dialog is on screen before it types a key into it (#2060).

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags;

use super::Emulator;

/// One row of the visible screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenRow {
    /// The characters of the row without its trailing blanks; a wide character counts once.
    pub text: String,
    /// The column after the first cell of the last character that is not blank: the row reaches
    /// the right edge when it is the width (a wide character there counts one column less).
    pub end: usize,
}

impl Emulator {
    /// The rows of the visible screen, top to bottom, and its width in columns.
    pub fn screen_text(&self) -> (Vec<ScreenRow>, usize) {
        let grid = self.term.grid();
        let cols = grid.columns();
        let rows = (0..grid.screen_lines())
            .map(|line| {
                let row = &grid[Line(i32::try_from(line).unwrap_or(i32::MAX))];
                let mut text = String::new();
                let mut end = 0;
                for c in 0..cols {
                    let cell = &row[Column(c)];
                    if cell
                        .flags
                        .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                    {
                        continue;
                    }
                    let ch = if cell.c == '\0' { ' ' } else { cell.c };
                    text.push(ch);
                    if ch != ' ' {
                        end = c + 1;
                    }
                }
                ScreenRow {
                    text: text.trim_end().to_owned(),
                    end,
                }
            })
            .collect();
        (rows, cols)
    }
}
