# Appearance, color schemes and sounds

Read before you touch the Appearance page, light and dark, the fonts, color schemes or sounds.

## Appearance page

- It is helix's page with poimen's sections added; theme and UI font items are replaced by custom controls.
- Font sizes are plain number inputs that save on change, because `hx-input-number` clamps and saves on every key.
- `config.json` stays the only place of theme and fonts (no `HxTheme` storage key), so export, import and the watcher keep working.
- Density is off: poimen sizes its controls in px, so compact density would only shrink helix's rem-sized parts.
- helix sets the root font size from the store, but poimen's UI font size is the body size, so `styles.css` keeps the rem base at `initial`.

## Light and dark

- There is no own `prefers-color-scheme` watcher: `HxTheme.mode` is the stored `theme`.
- A single scheme that fixes light or dark wins over the stored theme without changing it; one side of a pair leaves it to the theme.
- While a scheme is previewed the sync effect applies nothing, and leaving the page ends the preview.

## Sounds

- Nothing plays for the first snapshot of a backend session or for a blocked machine; one sound per 2 s, blocked wins.
- A custom sound file is read by the path in the settings, never by one the caller passes.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0002](../../adr/0002-color-schemes.md): color schemes: bundled and imported, a derived chrome, the `colorSchema` setting.
