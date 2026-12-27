# Agent status and notifications

Read before you touch status reports, their mapping onto panes, the attention, silent or warning marks, the `notify` hooks or system notifications.

- The server stores the hook-reported status per terminal and drops a stale `seq`; clients show the snapshot.
- Claude Code events that need a newer CLI are installed only when `claude --version` allows them.
  Copilot has no version gate, unverified for older versions.
- The tool text of a `PermissionRequest` is only a fallback message: it must not replace the text of a notification.
- A model switch is a report of its own that touches no status, text or session.
  An older server answers `unknown_method` and the hook ignores it, never with a stand-in status.
- The hooks report no end of a failed turn, so an input with Enter sets `error` to `idle` in the server.
  A program with its own OSC 7501 status is left alone.
- `tone=warning` counts only with `state=done` and is kept only for `done`, so any later report without it clears it.
- Silent: terminal output is no sign of life, only a repeated OSC 7501 report or a hook is.
  A long-running program without a hook-capable agent (a loop that waits for CI) repeats its `working` report within `agents.silentAfter`.
- The `notify` hooks read the config at each event, and a failed one is only a `server.log` line.
  The Test button of the settings runs the same code in the app, not in the server.
- Agent questions are answered with typed keys, not with hook output: the status hook must not wait (2 s budget, fails open), and a held `PermissionRequest` hook would hold every permission dialog, also those the user answers at the desk.
  The keys were checked by driving Claude Code 2.1.348 in a PTY: a digit selects an `AskUserQuestion` choice and submits it, `1` allows a permission once, Esc denies it; the number of "No" varies, so it is not used.
- Any input after a question was asked refuses its answer: a local key may have answered it, and the screen may then show a later dialog whose hook has not reported yet.
  Any input counts as answering at the terminal, also an arrow key that only moves the selection: the next dialog may look like the one answered, so the screen check alone cannot tell.
- A lost hook report of a queued dialog is invisible, so `agent.answer` also reads the server's screen and types only into the dialog it recognizes (`claude_dialog.rs`).
  Its layout was read from Claude Code 2.1.350 in a PTY: the dialog sits below the last `─` rule with `❯` on entry 1; a subagent's dialog sits above the prompt box, which keeps the focus, so a key would go into the box.
  A call is matched whole, never as part of a row: the queued call is drawn above the dialog on screen, and a command can be the start of another.
  A long call is hard-wrapped behind `│ `, so a break is only trusted in a row that reaches the edge: a space at the break is not drawn.
  The `Glob` and `Grep` tools did not exist in that build, so their dialog was never seen and they offer no question.
- The app decides when a system notification is sent, from the result of `Attention.observe` that also feeds the notification center and the sounds, because only the app knows whether its window is focused.
  With the app closed nothing is shown; the `notify` hooks of the server cover that.
- System notifications are sent by the app from Rust, through `tauri-plugin-notification` except on Windows, never from the webview and never with a listener.
  A handler registered with `on_action`, or an `onAction` listener of the webview, makes the plugin wait on a thread per notification on macOS and Windows, and on macOS that wait polls the Notification Center from the main run loop: enough of them froze the window.
  The source scan and the capability check in `src-tauri/tests/` and the lockfile check of the console tests fail on that.
- Only Windows reports a click on a notification without waiting for it, through the `Activated` callback of the toast, so Windows shows it with `tauri-winrt-notification` directly.
  On macOS and Linux a click is reported only to a caller that waits for or tracks each notification, which poimen does not do.
