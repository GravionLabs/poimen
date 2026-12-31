# Toasts and loading states

When to use a toast, an inline state or a notification: [UI style guide](../../STYLEGUIDE.md).

- The one toast stack is a `popover="manual"` layer, so it is readable above a modal dialog.
  Every change of the message list shows the popover again, which moves it in front of a dialog opened since.
- The status bar `warning` is only for layout warnings and "Opened the existing space"; a service reports a result as a toast.
- A failed settings write sets the inline `writeError` and shows an error toast; nothing is only logged.
- "Fetch all" shows only a summary, because a toast per step would pile up.
- Views never time a placeholder by hand: `ui/loading/delayed.ts` has the delays for skeletons and busy labels.
  A control that starts an action is disabled at once, and only its changed label waits.
- Task progress marks setup and agent start together, because both run in one `create_space` call.
