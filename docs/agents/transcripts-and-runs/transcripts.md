# Agent transcripts

- Transcripts are only read, and the format belongs to the agent's CLI: unknown entry types and fields are skipped, and missing or malformed usage is `None`, never an error.
- The session file of Codex CLI is parsed from its source at tag `rust-v0.180.0`, not from a real file: a shape that differs shows as a missing message.
  A prompt and an answer are written twice (`response_item` and `event_msg`); only one copy of each is read, and which holds the prompt depends on the history mode.
  Tokens come from `token_usage_record` only: a `token_count` line repeats running totals and has no response id to count it once.
- For a pane on a machine, an offline machine is an error, never the local files (`docs/protocol.md` "Agent transcripts").
- Messages of the main agent are off by default.
  They are an update of their own because `UsageSum::apply` counts `Update::Entries` as a subagent's.
  Only with them on does the `Tailer` notice a replaced transcript file.
  A remote follow with them has its own reader name (`<key>:main`), so switching the option cannot make two pollers restart each other's reader.
- Claude Code also reports its status through OSC 7501 after the first hook report, so the server's `info.agent` is then the program's record.
  `sync_hook_session` gives it the session id and model of the hook record behind it (also a new session after `/clear`).
  Read the agent kind from the hooks (`hook_agent_kind()`, `hook_agent`, `pane.hook_agent`), not from `info.agent`.
- An agent board card follows the transcript of its session only while the board exists.
  A remote card has no pull request, since the lookup covers local directories only.

## Token totals

- Totals include the subagent files.
- A failed watch keeps the last samples of its terminal, so an offline machine keeps its numbers.
- The tokens of a run have no `paneOf` fallback: it may pick another agent pane of the repository.
- The Copilot log has no usage per message, so Flow nodes hide the token row for it.
