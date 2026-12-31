Extends: node_modules/@gravionlabs/helix-ui/styleguide/STYLEGUIDE.md

# UI style guide

Binding for every UI change. Read the base guide named above first (installed by `pnpm install`), then this file. This file holds only poimen's own rules and deviations; where it says nothing, the base applies. A deviation not listed here needs a reason in the PR. How the parts are wired is in the topic files of [agents/frontend.md](agents/frontend.md).

## Color

- The chrome, the `--app-action*`, `--status-*` and `--origin-*` tokens follow the color scheme ([ADR 0002](adr/0002-color-schemes.md)); `src/styles/control-colors.css` maps Helix's button and toggle tokens onto them, and is the only place besides the mode tabs of the command palette that sets the color of a control.
- The border of a control is Helix's (`--h-border-control`, at least 3:1); a box the app draws as a control uses that token.

## Typography and spacing

- `--h-font-size-xs` is the smallest text; only a glyph used as a mark scales it, with `calc()`.
- Size or tint a control with tokens on its container and select it by class only for the layout of a row or surface.

## Components

### Buttons, tags and fields

- The filled primary of a surface is the action the surface exists for (Save, Install).
- Low-weight actions (Cancel in a row, Reset, a link-like step) are `variant="text"`. `severity="danger"` is filled only when it is the one action of a confirmation, else outlined or text.
- A status, count or label that does nothing is an `hx-tag` or plain text: no border, no pointer cursor, no hover. If it can be clicked it is a button (`variant="text"`), with its hover and `:focus-visible` state.
- Inputs and selects in a row use `height: var(--control-height)`, so `align-items: center` lines them up with the buttons.

### Context menus

- Every context menu is an `app-context-menu` (`src/app/ui/context-menu/`, model in `menu-model.ts`): the parent renders it with `@if` at a point (`at`) with `MenuGroup`s and handles `picked` and `closed`.
- The component owns backdrop, focus, keyboard, clamping and disabled entries. A component has no menu CSS.

### Dialogs

- Every dialog is an `app-dialog-shell` (`src/app/ui/dialog-shell/`): a native modal `<dialog>` with the heading, the one close icon button and the content projected.
- Every dialog sets `size`, the Helix dialog size class (`--h-dialog-<size>-width`, ADR 0013 of Helix), by its content:

  | Dialog type | `size` |
  | --- | --- |
  | Confirmation or short question (close, discard, remove, restart, install hooks), a short pick list | `sm` |
  | A few fields (new space, rename, machine, pull request), a list, or an approval that shows the text to approve | `md` |
  | Wide form or table (issue picker, project commands to trust, server install plan) | `lg` |

  `width` (a CSS length) replaces the class only for content that fits none, and the PR says why. The shell never gets wider than 92vw.
- Buttons go in a `.dialog-buttons` element: Cancel first, the confirming action last. Shared rules for `.hint`, `.error`, labels and fields are under `dialog.dialog` in `src/styles.css`.
- The shell owns focus, Tab, Escape and Enter. `[cancelDefault]="true"` puts the focus on Cancel for a destructive or risky confirmation.
- A dialog spec checks focus on open, Escape and focus return with `ui/dialog-shell/dialog-contract.ts`.

### Flow nodes

A node of the Flow tab shows its kind by the bar at the top, the icon and the word, and its state by the stripe at the left, the border and the sign in the corner (`hx-flow`): one color never says both.
The map is `src/app/bottom-panel/flow-kinds.ts`; an unknown kind is neutral.
A line has the state of the node it leads to.

## UX rules

### Feedback

Feedback and interaction rules: `ux-rules.md` of the base guide (`node_modules/@gravionlabs/helix-ui/styleguide/ux-rules.md`).

- Toast (`SpaceActions.notify` and `fail`): a result the user did not watch, or why a write failed.
- Inline: a lasting state (disconnected, read-only).
- Agent events (waiting, done, failed): the notification center and, while the window is not focused, system notifications, never a toast.

## Enforcement

`pnpm lint`, `pnpm test`, `pnpm ratchets` and `pnpm e2e` hold these rules.

## Deviations

| Base rule | This project | Reason |
| --- | --- | --- |
| components.md: a secondary action is `filled` `secondary` | `variant="outlined" severity="secondary"` | |
| components.md: forms use the default size; the app sets no height on a control | Small is the default in dense rows, every select and text input is `size="small"`, and `src/styles.css` sets one `--control-height` | One height lines up the controls of a row |
| components.md: `input[hx-radio]` for a radio | Radios stay native | |
| components.md: `hx-select` for `<select>` | The run picker of the bottom panel is native | It needs option groups |
| components.md: rows are `hx-list-row`s | The sidebar's space cards are hand-built | Treeitems with nested buttons, drag and a tree keyboard that `hx-list` does not have |
| components.md: no app component that redraws a Helix one (`hx-menu`) | `app-context-menu` | |
| dialogs.md: `hx-dialog`, `hxDialogFooter` without a wrapper, `HxConfirmationService`, no own focus or Enter handling | `app-dialog-shell` with `.dialog-buttons`, which moves the focus and handles Enter; confirmations use it too | |
| ux-rules.md: a toast never carries an error the user has to act on | The reason of a failed write is a toast (a failed settings write is also inline) | |
