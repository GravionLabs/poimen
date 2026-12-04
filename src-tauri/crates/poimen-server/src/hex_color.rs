//! The `#rrggbb` color of a request and `server.set_colors`.

use alacritty_terminal::vte::ansi::Rgb;
use poimen_protocol::{ErrorCode, SetColors};
use serde_json::json;

use crate::{ApiResult, Shared, emulator::Colors};

/// `server.set_colors`: the colors the terminals answer color queries with; the palette keeps
/// the current one unless the request has all 16 colors.
pub(crate) fn server_set_colors(shared: &Shared, p: SetColors) -> ApiResult {
    let mut colors = Colors {
        foreground: parse_hex(&p.foreground)?,
        background: parse_hex(&p.background)?,
        ..Colors::default()
    };
    colors.cursor = match &p.cursor {
        Some(c) => parse_hex(c)?,
        None => colors.foreground,
    };
    let mut current = shared.colors.write().unwrap_or_else(|e| e.into_inner());
    colors.ansi = current.ansi;
    if let Some(palette) = &p.palette {
        if palette.len() != 16 {
            return Err((
                ErrorCode::InvalidParams,
                "palette needs exactly 16 colors".into(),
            ));
        }
        for (slot, c) in colors.ansi.iter_mut().zip(palette) {
            *slot = parse_hex(c)?;
        }
    }
    *current = colors;
    Ok(json!({}))
}

/// `#rrggbb` (the `#` optional).
pub(crate) fn parse_hex(value: &str) -> Result<Rgb, (ErrorCode, String)> {
    let bad = || {
        (
            ErrorCode::InvalidParams,
            format!("{value:?} is not a #rrggbb color"),
        )
    };
    let hex = value.strip_prefix('#').unwrap_or(value);
    if hex.len() != 6 || !hex.is_ascii() {
        return Err(bad());
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| bad());
    Ok(Rgb {
        r: byte(0)?,
        g: byte(2)?,
        b: byte(4)?,
    })
}
