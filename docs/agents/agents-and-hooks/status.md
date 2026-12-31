# Agent status and notifications

- The tool text of a `PermissionRequest` is only a fallback message: it must not replace the text of a notification.
- A model switch is a report of its own that touches no status, text or session.
- The hooks report no end of a failed turn, so an input with Enter sets `error` to `idle` in the server.
  A program with its own OSC 7501 status is left alone.
- `tone=warning` counts only with `state=done` and is kept only for `done`, so any later report without it clears it.
- Silent: terminal output is no sign of life, only a repeated OSC 7501 report or a hook is.
  A long-running program without a hook-capable agent (a loop that waits for CI) repeats its `working` report within `agents.silentAfter`.
- The `notify` hooks read the config at each event, and a failed one is only a `server.log` line.
- Agent questions are answered with typed keys, not with hook output: the status hook must not wait (it fails open), and a held `PermissionRequest` hook would hold every permission dialog, also those the user answers at the desk.
  The number of "No" entries varies, so no key for it is used.
- Any input after a question was asked refuses its answer: a local key may have answered it, and the screen may then show a later dialog whose hook has not reported yet.
  Any input counts as answering at the terminal, also an arrow key that only moves the selection: the next dialog may look like the one answered, so the screen check alone cannot tell.
- A lost hook report of a queued dialog is invisible, so `agent.answer` also reads the server's screen and types only into the dialog it recognizes (`claude_dialog.rs`).
  A key for a subagent's dialog would go into the prompt box, which keeps the focus.
  A call is matched whole, never as part of a row: the queued call is drawn above the dialog on screen, and a command can be the start of another.
  A long call is hard-wrapped behind `│ `, so a break is only trusted in a row that reaches the edge: a space at the break is not drawn.
  The `Glob` and `Grep` tools did not exist in that build, so their dialog was never seen and they offer no question.
- The app decides when a system notification is sent, from the result of `Attention.observe` that also feeds the notification center and the sounds, because only the app knows whether its window is focused.
  With the app closed nothing is shown; the `notify` hooks of the server cover that.
- Only Windows reports a click on a notification without waiting for it, through the `Activated` callback of the toast, so Windows shows it with `tauri-winrt-notification` directly.
  On macOS and Linux a click is reported only to a caller that waits for or tracks each notification, which poimen does not do.
