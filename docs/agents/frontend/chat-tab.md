# Chat tab

Read before you touch the chat view of a pane.

- It takes no controller and sends nothing but what `app-prompt-bar` sends.
- It has its own `Subagents` with `mainEntries: true`.
  `chatItems` treats every user text as a prompt, unlike `transcriptItems` of the Output panel.
- The `chatMarkdown` pipe is pure, so old answers are not rendered again.
  A link opens only for `http(s)`.
- A failed watch offers Retry, because `Subagents` retries only a transcript that is not there yet.
- A server without `main_entries` is detected by answers without messages, and reported for remote panes only after a delay.
