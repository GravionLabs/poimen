# Agent scripts

Read before you touch the Scripts tab, the script editor or a script run.

## Decisions

- [ADR 0040](../../adr/0040-scripted-runs-agent-scripts-triggered-runs-and-gh-aw.md) "Agent scripts" and "GitHub Agentic Workflows": format, listed tools only, trust per file; gh-aw workflows run locally as agent scripts.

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
- Pinned scripts are toolbar buttons with a fixed inline count, not a measured one, so every width shows the same; the rest go into a "+N" menu.
  A pinned name without a valid script stays listed as "pinned, missing" so it can be unpinned, and a remote space keys its pins by machine.
- The source editor of the script editor reports only the user's edits.
  Outside text is applied as a remote transaction and only when it differs after CRLF normalization, so the cursor stays.
  Tab indents and Escape leaves the editor, after closing the search panel.
- gh-aw workflows (#1888): the library's `dir::list_root` lists `.github/workflows/*.md` with gh-aw frontmatter beside the project scripts; a plain `.md` there is skipped.
  A row has `ghAw`, its `notices` (the library's warnings, then poimen's own from `poimen-core/src/gh_aw.rs`) and `needsEvent`.
  It runs with the place `workflows` (`ScriptRuns.start` picks it from `ghAw`), is trusted per hash under `.github/workflows/<file>`, and is never written: the backend refuses save, create, duplicate and delete, and its title opens no editor.
  A workflow that reads `${{ github.* }}` does not run from the Scripts tab or the palette, only from the agent action menu of an issue or pull request.
- A run on an issue or pull request, and a run of a workflow with `safe-outputs`, starts `poimen-server script-run`, not the `agent-scripts` binary: the runner's CLI takes no event context and no MCP server, only its library does.
  The text of the item reaches it in a private file, never in the argv, and is read with `gh` by the Tauri command, so the frontend cannot choose what the expressions say.
- Safe outputs: `script-run` puts `--mcp-config` and one `--allowedTools mcp__safeoutputs__<tool>` per declared output into `isolate_args` of `claude`: the runner copies those as they are (no placeholder expansion of the JSON) and adds them whatever the script lists; a definition without `isolate_args` gets none, so the runner still refuses it.
  The limits are checked by `poimen-server` when it keeps an item, not by the MCP process, so a restarted MCP process cannot reset a count.
  The items die with the server process; a remote run keeps the notice that it collects nothing.
- The preview of the safe outputs opens when a local run with items ends; a trusted workflow gets it too, because the trust covers the prompt, not what the agent wrote.
  The apply reads the item from `poimen-server` again by run and id, so the frontend only names which item, never what is written; bodies go to `gh api` as JSON on stdin.
  Every write goes through the REST issues endpoints, which also take a pull request number; `gh issue edit` would not.
  A pull request is committed in a private `GIT_INDEX_FILE` on `HEAD`, so the run's checkout and index stay untouched, and is pushed only when every push URL of `origin` (`git remote get-url --push --all`, so a `pushurl` or `pushInsteadOf` the agent may have set counts) is the item's repository.
  Its branch is the agent's name plus a suffix of the run and item: the agent's name alone could be `main`, and a plain push fast-forwards it.
  The `.github/workflows/` refusal is checked on the diff text for the preview and again on the tree that would be pushed, which is what holds whatever the text looks like.
  A result's link lives in the dialog only; that the item was applied or dropped is marked in the server first, so a preview opened again never writes it twice.
- "Run on GitHub" and "Try in a scratch repository" (`core/gh-aw-cloud.ts`, `gh_aw_cloud.rs`) run no local file, so the trust of a workflow is not asked for them; their confirmation is the consent.
- A trial runs in a new directory below poimen's state directory: `gh aw trial` writes `trials/` into its working directory, which must not be the repository.
  Outside a repository it needs `--logical-repo`, and its own directory holds only its result file.
  It runs in a pane, not through `Client::mutate`, because gh-aw asks questions there (its own confirmation, the Actions settings of a new trial repository).
- The library reads no `on` of a workflow: every place that loads one for its triggers fills `triggers` with `gh_aw_schedule` and `gh_aw_events` first.
  A scheduled run goes through the runner with `--triggered`, which starts no MCP server; only a workflow with `safe-outputs` or an event goes through `script-run`.
  `claude --safe-mode` drops the servers of `--mcp-config` too (measured with 2.1.352), so that run has no `--safe-mode`.
  Without it `--restricted`, `--setting-sources ""`, `--strict-mcp-config` and `--disable-slash-commands` still loaded no `CLAUDE.md` or `AGENTS.md` (also nested ones at a `Read`), auto memory, skill, agent, command, hook, plugin or `.mcp.json` of the user or the repository.
  Check that again when the arguments of a triggered run change.
  The fuzzy times are picked by poimen's own seed, not gh-aw's hash, so they differ from the compiled workflow's.
- Event triggers require write access of the actor because the text of the issue or comment goes into the prompt of an unattended agent on the user's machine.
  An event run takes `poimen-server script-run`, since the `agent-scripts` binary cannot take an event.
- The library computes `needs.activation.outputs.text` from title and body only, so a comment is given as the body when the prompt reads neither.
  A prompt that reads them too does not get the comment.
- gh-aw takes the trigger context only from an issue URL: for a pull request the trial runs without it.
