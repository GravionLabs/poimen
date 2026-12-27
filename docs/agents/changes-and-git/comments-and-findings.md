# Line comments, findings and review threads

Read before you touch line comments, review findings, review threads, sending to an agent or the line number menu.

## Comments

- A comment moves to sent only after a `started` outcome of `agent_prompt`; otherwise it stays pending with the error.
- The code fence of the prompt is longer than any backtick run in the quoted lines.
- A prompt over 4 000 characters is written to a file in the worktree's agent state directory instead.
  That write refuses symlinked directories, never overwrites and adds the directory to the repository's `info/exclude`.
- "Send to agent" on a selection adds a comment with an empty note and sends at once; with several agents and none picked it stays pending and the panel asks.
- The preview tab has comments only for a file inside a space or task repository, and none while editing.
- Stored line numbers are those of the file as last read: a comment made during an edit is mapped back, and a new read moves the stored ones.
- An open comment box is kept only on a user action, never from a reload: after a file is picked the diff editor briefly shows the new path with the old file's text.

## Findings

- The format is `docs/findings.md`.
- An invalid findings file never fails the diff.
- Findings are stale when their `sha` is not a prefix of `HEAD`.
- Finding lines are never rewritten in storage; they follow edits and reads in the editor only.

## Review threads

- The text of a thread is another person's, so it is shown as plain text and never rendered.
- A failed read never fails the diff.
- The path of a thread comes from GitHub: it is shown, never used to read a file.
- Anyone who can comment on the pull request writes a thread's text, so it reaches a prompt only through the user's click and only inside a fence below the line that marks it as data.
- The prompt is typed into the terminal and `agent_prompt` does not pass the server's control character check, so `threadComment` removes them: a `\r` in a body would be Enter and send what follows as a prompt of its own, without the data line.
- The quote is the tail of the diff hunk, not the working tree: local lines may have moved.
- The lines of a thread are GitHub's for the head of the pull request and are never rewritten; they follow edits in the editor only, as finding lines do.
- Threads on removed lines are listed apart because the inline layout has no editor for the old side.
- The stale note compares commits, so uncommitted edits made outside the editor can move a box without a note.
- Only the first comment's hunk is read, because hunks are long and every comment of a thread repeats it.

## Review guide

- The format is `docs/guide.md`.
- An invalid guide file never fails the diff.
- **Not in the guide** ignores the class filter, so no changed file is hidden.
- Viewed marks are UI state of this machine, like line comments, not state of the server.
- A mark holds the fingerprints of the files of its step and is dropped when one differs.
- A row of the guide list is a button, so the `n` and `p` listener must not skip it as it skips other buttons.

## Remote links

- "Copy remote URL" points at the pushed commit of `@{upstream}` (a rename is followed) without a fetch.
- It is disabled when the selected lines differ from the same line numbers in that commit, so a link never shows other code.
