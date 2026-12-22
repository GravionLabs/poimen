---
name: ng-helix
description: 'Build or modify Angular UI with Helix components (@gravionlabs/helix-ui): forms, dialogs, confirmations, lists, charts. Use when a task mentions Helix.'
license: MIT
---

## Basic Rules

- Verify the package and version first: `npm ls @gravionlabs/helix-ui`
- Inputs and outputs: read them on the component's Helix page, linked in `references/components.md`; offline, in the type declarations in `node_modules/@gravionlabs/helix-ui`. The installed types win over the page
- Before writing or reviewing templates and component CSS → read `references/controls.md`: no raw controls, and which element to use for a need (binding)
- UX: read [Helix UX rules](https://github.com/GravionLabs/helix/blob/main/docs/UX-RULES.md) and, when it exists, the app's `docs/STYLEGUIDE.md`
- All components are standalone: add each class to the component's `imports`
- Import from `@gravionlabs/helix-ui`; the chart from `/chart`, validators from `/validators`
- Load `styles.css` and `tokens.css` of the package once, globally

## References

Load the file for the task at hand. Paths are relative to this skill's directory.

| Topic         | File                       | Load when                                                                     |
| ------------- | -------------------------- | ----------------------------------------------------------------------------- |
| Controls      | `references/controls.md`   | Writing or reviewing templates and component CSS                              |
| Lint preset   | `references/lint.md`       | Installing or configuring `@gravionlabs/helix-lint` and its fast checks       |
| Components    | `references/components.md` | Which component, class, entry point or Helix page a need takes; its inputs    |
| Recipes       | `references/recipes.md`    | Building a form field, form, dialog, confirmation, path field or list of rows |
| Desktop frame | `references/desktop.md`    | Building the app shell or status bar, a Tauri app, or showing updates         |
| Migration     | `references/migration.md`  | Migrating an app from raw controls, adding the lint preset or its allowlist   |
| Testing       | `references/testing.md`    | Tests of Helix-based components                                               |
| Theming       | `references/theming.md`    | Colors, spacing, font sizes, dark mode, density, theme preset                 |

## Review rules

The rules and the element for each need: `references/controls.md`.

- 🔴 A raw `<button>`, `<input>`, `<select>`, `<textarea>` or `<progress>` without a Helix directive
- 🟡 Component CSS that styles controls, instead of the inputs of the control or the theme tokens

## Gotchas

- **`hxDialogFooter` works only inside `<hx-dialog>`**: a component opened by `HxDialogService` renders its actions in its own template
- **Confirmations need a host**: without `<hx-confirm-dialog />` (or `<hx-confirm-popup />` for a `target`) in the app, nothing is shown
- **`hx-field` holds exactly one control** (`hx-input`, `hx-checkbox`, `hx-radio`, `hx-switch`, `hx-select`); an input group is not supported inside it
- **Error text**: with Signal Forms `hx-field` shows the `message` of the first error, so give every rule one; Reactive and template-driven errors have no text, set `error` on the field
- **Helix `Validators` are not Angular's**: their errors are keyed by `ValidatorKey`, and the field does not see `required` from them (set `required`)
- **`hx-select` id and description**: `inputId`, `ariaLabel`, `ariaDescribedby`, not the native attributes
