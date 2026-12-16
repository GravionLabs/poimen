# Agent status and notifications

Read before you touch status reports, their mapping onto panes, the attention, silent or warning marks or the `notify` hooks.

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
  Any input counts as answering at the terminal, also an arrow key that only moves the selection: poimen cannot read the screen, so a question is offered only while the screen is known to show it, and after unknown input it is not.
