# Helix components

Read the inputs and outputs on the linked page. The pages are those of Helix `main`; where the installed package differs, its types win. Offline, read the type declarations in `node_modules/@gravionlabs/helix-ui` (`ɵcmp` and `ɵdir` hold selector, inputs and outputs):

```powershell
Get-ChildItem node_modules/@gravionlabs/helix-ui -Recurse -Filter *.d.ts | Select-String -Pattern 'class HxSelect\b' -Context 0,60
```

Entry point: `ui` is `@gravionlabs/helix-ui`; `/chart` and `/validators` are below it.

| Need or component | Class                                                          | Entry point   | Page                                                                                               |
| ----------------- | -------------------------------------------------------------- | ------------- | -------------------------------------------------------------------------------------------------- |
| Dialog            | `HxDialog`, `HxDialogFooter`, `HxDialogService`, `HxDialogRef` | `ui`          | [dialog](https://github.com/GravionLabs/helix/blob/main/docs/components/dialog.md)                 |
| Confirmation      | `HxConfirmationService`, `HxConfirmDialog`, `HxConfirmPopup`   | `ui`          | [confirm](https://github.com/GravionLabs/helix/blob/main/docs/components/confirm.md)               |
| Form field        | `HxField`                                                      | `ui`          | [form-field](https://github.com/GravionLabs/helix/blob/main/docs/components/form-field.md)         |
| Field with addons | `HxInputGroup`, `HxInputGroupAddon`                            | `ui`          | [input-group](https://github.com/GravionLabs/helix/blob/main/docs/components/input-group.md)       |
| Inline message    | `HxMessage`                                                    | `ui`          | [message](https://github.com/GravionLabs/helix/blob/main/docs/components/message.md)               |
| Grouped controls  | `HxFieldset`                                                   | `ui`          | [fieldset](https://github.com/GravionLabs/helix/blob/main/docs/components/fieldset.md)             |
| Select            | `HxSelect`                                                     | `ui`          | [select](https://github.com/GravionLabs/helix/blob/main/docs/components/select.md)                 |
| Checkbox, switch  | `HxCheckbox`, `HxSwitch`                                       | `ui`          | [form-controls](https://github.com/GravionLabs/helix/blob/main/docs/components/form-controls.md)   |
| List of rows      | `HxList`, `HxListRow`                                          | `ui`          | [list-row](https://github.com/GravionLabs/helix/blob/main/docs/components/list-row.md)             |
| Progress          | `HxProgressBar`                                                | `ui`          | [progress](https://github.com/GravionLabs/helix/blob/main/docs/components/progress.md)             |
| Chart             | `HxChart`                                                      | `/chart`      | [chart](https://github.com/GravionLabs/helix/blob/main/docs/components/chart.md)                   |
| Validators        | `Validators`, `ValidatorKey`                                   | `/validators` | [HELIX-UI, Validators](https://github.com/GravionLabs/helix/blob/main/docs/HELIX-UI.md#validators) |

Any other component: [component reference](https://github.com/GravionLabs/helix/blob/main/docs/components/README.md).

## Behavior the pages do not state

- Dialog: the type of the config of `HxDialogService.open` is `HxDialogConfig`.
- Confirmation: neither host component takes inputs from the app.
- Validators: add `required` for a mandatory value. After the message, `min`, `max`, `minLength` and `maxLength` take the limit, `pattern` a `regex`, `oneOf` and `allOf` the `options`; `oneOf` has no `allowEmpty`.
