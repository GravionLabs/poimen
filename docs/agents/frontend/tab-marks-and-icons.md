# Unread marks, icons and tooltips

Read before you touch attention marks, pane icons, the jump palette or tooltips.

- A pane counts as viewed only while the user is present: window visible and focused, and recent input.
  An agent that finishes on screen while the user is away stays unread, and the mark clears on the first input, not on focus.
  Presence listens for keydown in the capture phase, because xterm stops it.
- The unread color is derived per scheme as the ANSI color farthest from the status colors, at 3:1 on the background (`status-colors.spec.ts`).
  Color is not the only sign: the name is semibold and carries screen reader text.
- New icons come from Lucide (ISC, the notice is in `icon.ts`).
  Agent icons are poimen's own monograms or neutral glyphs, never a vendor logo.
- The kind icon follows `Terminal.hook_agent`, never `agent`: a program status names itself in `agent`, but the pane stays a shell.
  A fixture of an agent pane needs `hook_agent`.
- The model tier matches on the family name and guesses nothing: an unknown or missing model has no bars.
- `hx-tooltip` replaces `title` on icon-only controls, and labeled controls have no `title`.
  The `title-attributes` ratchet counts `title` per file, dialog `title` inputs included.
