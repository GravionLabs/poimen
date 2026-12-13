# Agent scripts

Read before you touch the Scripts tab, the script editor or a script run.

## Decisions

- [ADR 0019](../../adr/0019-agent-scripts-format-and-runner.md): agent scripts: Markdown with frontmatter, listed tools only, trust per file.

## Notes

- The app never parses a script itself: it uses the runner's library (`agent-scripts`), a git dependency pinned to a tag and the only `allow-git` source in `src-tauri/deny.toml`.
- The Scripts tab follows the space of the last active pane, so it keeps its space while the tab itself is active.
  A remote space lists its project scripts read-only; from there only the user directory can be written (see [`scripts-and-schedules.md`](../remote-machines/scripts-and-schedules.md)).
- There is no reload button, the directories are watched.
  The watch follows a script directory that does not exist yet through its ancestors, and ignores access events, because reading would reload forever.
- Editor: the text is the only state, and the form edits it with the `yaml` document API, which keeps comments, unknown keys and the prompt.
  The form never validates; a save does, with the library.
  Drafts use `\n` and a save restores CRLF.
  Drafts survive a reload of the list and leaving the tab.
- A save sends the file as last seen, and answers `changed` instead of writing when the disk differs.
  Events come only from the watched space, so a draft of another space is checked when shown and on save.
- Only a save trusts a script; create, duplicate and delete forget the trust of the path.
  File names with directories and links that leave the script directory are refused.
- A run passes the hash of the trusted read to the runner and never goes through a shell.
  A missing runner fails with a toast and starts no pane.
  The end of a run adds a notification, no toast.
