# Forms, rows and text sizes

Read before you touch a form field, a select, an input, a list of rows, font sizes, spacing or status bar tones.

- Label, hint, error and required come from `hx-field` around one control; a component builds no markup or CSS for them (`ui/input-usage.spec.ts`, `ui/select-usage.spec.ts`).
  A spec finds the shown error as `.hx-field-error-shown`.
- `hx-select` `[options]` come from a `computed` (`ui/select/select-options.ts`), because a new array rebuilds the open list.
  An action picker has a `placeholder` and resets itself with `#pick` and `pick.value.set(null)`.
- In a dialog the list of a select opens inside the dialog, because the page behind a modal dialog is inert, and the shell leaves the keys of an open list alone.
- Specs drive a select with `src/testing/select.ts`.
- An error the user has to act on outside a field is `<hx-message severity="error" size="small">`, which is the alert itself.
- `styles.css` sizes inputs with zero specificity (`:where`), so a component may shape a search field.
  It hides the field labels of a pane grid row on a wide window, where the header names the columns.
- Rows are `hx-list-row` in an `hx-list`, which owns the keyboard.
  In a palette the focus stays in the field, `[selected]` is the highlighted row of a `listbox`, and the jump palette swallows Tab so the list's tab stop is never entered.
  A disabled palette row is `aria-disabled` and stays hoverable, so its `title` can say why.
- The sidebar's space cards stay hand-built (`hand-built-rows` ratchet).
- Type scale and spacing tokens are checked by `ui/component-styles.spec.ts`; between or beyond the spacing steps use `calc(var(--h-space-1) * n)`.
  Shadows and backdrops are `--h-overlay-popover-shadow`, `--h-overlay-modal-shadow` and `--h-mask-background`.
- `src/styles.css` sets `--h-warn-color` and `--h-error-color`, because helix-app's status bar fallbacks are muted colors.
