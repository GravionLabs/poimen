# Dialogs and context menus

Read before you touch a dialog, the dialog shell or a context menu.
The rules are in the [UI style guide](../../STYLEGUIDE.md).

- The dialog shell and `Icon` use decorator inputs because the specs run without Angular's compiler transform.
- The shell focuses the first field, else the confirming button.
  `[cancelDefault]="true"` puts the focus on Cancel and Enter does not confirm.
  Enter inside a form, on a button or in a list is left to that element.
- `app-context-menu` owns backdrop, focus, keyboard, separators, headings, clamping and disabled entries.
  A disabled entry stays focusable and its reason is the tooltip.
