# Terminal tab heads and the new pane dialog

Read before you touch the head of a terminal tab, the silent or warning state, the tab width or the "New pane" dialog.

- A silent agent adds no text to its tab: the spinner stands still as a dashed arc and the tooltip says for how long.
- `app-tab-head` shows the spinner while a pane is `working`, silent or not, in the room of the 8px dot.
- "Done with a warning" is a diamond, so it does not rely on color, and it counts like `blocked` and `error` wherever a pane needs attention.
- `--tab-width` is only the maximum of a tab; a tab is as wide as its content, so a short title leaves no gap before the close button.
- New pane sends no directory, so the server uses the space directory.
  A failed agent start keeps the shell pane.
- Each type in the dialog is a label row around a visually hidden radio, so arrow keys, Tab and screen readers stay native.
  A double click submits from the label, not the hidden radio.
