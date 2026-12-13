# Toasts and loading states

Read before you touch toasts, result messages, settings write errors, loading placeholders, busy labels or reduced motion.
When to use a toast, an inline state or a notification: [UI style guide](../../STYLEGUIDE.md).

- The one toast stack is a `popover="manual"` layer, so it is readable above a modal dialog.
  Every change of the message list shows the popover again, which moves it in front of a dialog opened since.
- Services report results through `SpaceActions.notify` and `fail`, not the status bar `warning`, which is left for layout warnings and "Opened the existing space".
- A failed settings write sets the inline `writeError` and shows an error toast; nothing is only logged.
- "Fetch all" shows only a summary, because a toast per step would pile up.
- Views never time a placeholder by hand: `ui/loading/delayed.ts` has the delays for skeletons and busy labels.
  A control that starts an action is disabled at once, and only its changed label waits.
- Task progress marks setup and agent start together, because both run in one `create_space` call.
- With `prefers-reduced-motion` the working dot is a static ring and transitions leave out `transform` (`ui/reduced-motion.spec.ts`).
