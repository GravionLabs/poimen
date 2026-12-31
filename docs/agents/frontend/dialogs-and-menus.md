# Dialogs and context menus

The rules are in the [UI style guide](../../STYLEGUIDE.md).

- The shell focuses the first field, else the confirming button; with `[cancelDefault]="true"` Enter does not confirm.
  Enter inside a form, on a button or in a list is left to that element.
- A disabled entry of `app-context-menu` stays focusable and its reason is the tooltip.
