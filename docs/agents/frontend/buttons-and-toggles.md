# Buttons and toggles

Read before you touch button colors, toggle or select buttons, filters or progress bars.
The rules are in the [UI style guide](../../STYLEGUIDE.md).

- Helix's button tokens are mapped onto the derived chrome in `src/styles/control-colors.css`; `src/app/ui/button-contrast.spec.ts` checks every bundled scheme.
- A raw `<button>` fails `helix/no-raw-control` in templates and the `raw-button` ratchet in TypeScript; the exceptions carry their reasons.
- A button on a special surface (toolbar, terminal search bar, explorer tree row) is still `hx-button`, with the surface's colors and height in the component CSS.
- A progress bar is `hx-progress-bar` with `[showValue]="false"` and an `[ariaLabel]`; its height is `--h-progressbar-height`.
- Reference surfaces: settings Appearance and the hooks dialog.
- A set toggle and the chosen select-button option have an accent tint and border; the solid accent stays the primary action's.
  The `--h-togglebutton-*` tokens are set once in `src/styles/control-colors.css`, and a component overrides none of them (`src/app/ui/toggle-contrast.spec.ts`).
- A filter that is neither (a button or a select) gets the class `app-filter-set` while set, with no color or pressed style of its own.
  A select is set while its value differs from its default.
- Text, counts and badges inside a set button take the label color, and a badge there has no tint of its own.
