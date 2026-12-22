# Tokens and theming

Change the look through Helix tokens (`--h-*` CSS custom properties) and the theme service, not through component CSS. Values, dark mode, density and presets: [Helix theming](https://github.com/GravionLabs/helix/blob/main/docs/THEMING.md). Check an unknown name in the installed `node_modules/@gravionlabs/helix-ui/tokens.css`.

## Surface roles

Use a role, not a step of the grey scale. Light and dark values: [surface roles](https://github.com/GravionLabs/helix/blob/main/docs/THEMING.md#surface-roles).

| Token                 | Used for                              |
| --------------------- | ------------------------------------- |
| `--h-surface-frame`   | Ground behind the shell               |
| `--h-surface-panel`   | Content panel, nav rail, page         |
| `--h-surface-card`    | Cards, table head, code               |
| `--h-surface-overlay` | Dialog, popover, menu                 |
| `--h-surface-hover`   | Hovered row, menu item, rail link     |
| `--h-border-panel`    | Hairline around panels and cards      |
| `--h-border-divider`  | Lines inside a panel (rows, dividers) |

The roles switch with dark mode, so write no dark rule for them.

## Density

`setDensity(null)` of `HxTheme` returns to the density of the preset. Do not set the root font size or smaller paddings in app CSS to get a dense look: use `density: 'compact'`.

## Type scale and spacing

`--h-font-size-{xs,sm,md,lg,xl,2xl,3xl}` and `--h-space-1` to `--h-space-8`. Values: [type scale and spacing](https://github.com/GravionLabs/helix/blob/main/docs/THEMING.md#type-scale-and-spacing).

## Theme presets

`setPreset()` with an unknown name throws; `presetNames` lists the valid ones.

## Replacing hard-coded values

| Hard-coded                        | Replace with                                                         |
| --------------------------------- | -------------------------------------------------------------------- |
| `font-size` in px or rem          | `var(--h-font-size-*)`: the step nearest at the 14 px root           |
| `padding`, `margin`, `gap` in px  | `var(--h-space-*)`: the step nearest at the 14 px root               |
| Page, panel, card, popup colour   | The surface role of that level                                       |
| Hover background                  | `var(--h-surface-hover)`                                             |
| Border or line colour             | `var(--h-border-panel)` or `var(--h-border-divider)`                 |
| Text colour, secondary text       | `var(--h-text-color)`, `var(--h-text-muted-color)`                   |
| Accent, text on the accent        | `var(--h-primary-color)`, `var(--h-primary-contrast-color)`          |
| Radius                            | `var(--h-border-radius-md)` (6 px, panels and cards)                 |
| Status colour (error, success, …) | The `severity` input of a component ([components.md](components.md)) |

Replace by meaning, not by the closest colour: a token switches with dark mode, the matched hex does not.

## Overriding a token

Only when no role, scale step or preset gives the look: [overriding tokens](https://github.com/GravionLabs/helix/blob/main/docs/THEMING.md#overriding-tokens-in-an-application) with `:root:root` after `tokens.css`, dark with `:root:root.app-dark`. Define raw values only in that file; the lint preset allows it with a `helixAllow` entry ([migration.md](migration.md)).
