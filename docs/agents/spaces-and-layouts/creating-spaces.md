# Creating spaces

Read before you touch `space.create`, `space.apply_layout`, "New space…", a linked issue or the start lane.

## Server create

- `space.create` without `layout` builds the layout; `layout: false` is the empty space that `Client::create_space` asks for.
- The server reads the project files and the user config on every request.
  A trust answer is stored before the first terminal starts, and commands are typed only after the lock is released.
- App and server both write `config.json`, so a write goes through `settings::save_with`: it reads right before the write, changes one key and keeps comments.
  `trust_project` refuses to overwrite a `trustedProjects` value it cannot read.

## New space and linked issue

- "New space…" and "New worktree space…" are disabled for a space of a machine: the dialog and the worktree command are local only.
- `branch_worktree` does not fetch for a given base, and it uses an existing branch or worktree as it is, so a retry after a failed space works.
- `Space.issue` is set only at creation, never changed later and not derived from the branch.
  It is additive without a `PROTOCOL_VERSION` step: an older server drops it.
  An existing space is only focused and keeps what it has.
- It is not `Terminal.task`, which scripted agent-events runs use.
  The console ignores the `issue` token, and the chip opens only github.com URLs.

## Start lane

- A space made for a started task begins in the start lane; no lane flagged `start` means no `status` is sent.
- The app reads the lanes from its own user config, also for a space on a machine.
- A space made any other way has no status, finishing a task never moves it, and an older server ignores `status`.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0028](../../adr/0028-user-defined-status-of-a-space-and-a-space-board.md): user-defined status of a space and a board of lanes; no automatic GitHub moves.
- [ADR 0041](../../adr/0041-agents-started-without-asking-worktree-workers-other-spaces-and-cleanup.md): "Starts in another space": without asking, behind a setting.
