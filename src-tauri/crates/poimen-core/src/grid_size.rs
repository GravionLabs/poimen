//! The size limits of the headless terminal grids.

/// The fewest columns a grid may have: `alacritty_terminal` hangs or panics when a wide character
/// has one column. Only the grid is widened; the PTY keeps the size the client asked for.
pub const MIN_COLS: u16 = 2;
