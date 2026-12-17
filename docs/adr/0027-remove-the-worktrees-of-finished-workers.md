# ADR 0027: poimen removes the worktrees of finished workers

- Status: Superseded by [ADR 0041](0041-agents-started-without-asking-worktree-workers-other-spaces-and-cleanup.md)
- Date: 2026-12-01
- Issues: #1556, Feature #1516
- Amends: [ADR 0025](0025-worktree-workers-open-in-the-calling-space.md) (cleanup)

## Context

A worktree of `start_agent` and its terminal stayed until a person removed them. The delivery skills tried to remove worktrees themselves, which only finds those of one host: after one run of a PBI four were left. The host that creates a worktree removes it.

## Decision

`poimen-server` removes a worktree, with the terminals of its workers, once the work in it is over. It is on by default; `agents.removeFinishedWorktrees: false` turns it off, and an unreadable config counts as off.

- **Only what `start_agent` created.** `terminal.create` carries `worker_worktree`; the server records a worktree the start made (in `worker-worktrees.json` beside `server.json`) and marks it with a file in the worktree's own git directory, which goes with the worktree. A reused worktree gets no record; another one later made at the same path has no marker.
- **When.** Every worker listed is `done` for two minutes, the last one that ran ended `done`, and the worktree is detached, or its branch is merged into `release/next` or the default branch of `origin`, or the branch was on `origin` and is not any more. A branch without a commit of its own is not "merged". A worktree that stays is checked, and `origin` asked, at most once a minute.
- **Nothing is forced.** The worktree stays with uncommitted or untracked changes; with a commit that is on no remote branch (the last commit seen on `origin/<branch>` counts, so a squash merge with a deleted branch does not keep it); with another branch checked out, a protected branch, a lock or another worktree inside it; with a terminal that is not its worker's, a space open on it, input or an unsent prompt after `done`, or a running child task; with a report its busy starter was not told of yet (that one waits without a reason).
- **The user's stays the user's.** A terminal without `started_by` in it marks the record for good.
- **Project rules** are those of "Clean up merged tasks": a trusted `teardown` runs first (once per piece of work); an untrusted one, or a task mode with its own `cleanup` command, keeps the worktree.
- **The reason** is the token `worktree_kept` on the worktree's terminals; the app shows it on the sidebar row and the tab.
- The local branch is deleted only while it is at the checked commit. Remote branches are never deleted.
- `wait_any` answers `gone` for a terminal closed before the wait started, with a note.

## Consequences

- This is the second case besides hibernation (ADR 0014) in which the server ends a terminal without a user action.
- Closing a worker's terminal drops its `report_done` report; a lead reads it within the two minutes.
- A worker of a harness without status reports is never `done`, so its worktree stays.
- An older server ignores `worker_worktree` and removes nothing; the protocol version does not change.
- Ignored files (a build directory, a local `.env`) go with the worktree, as with `git worktree remove`.
- Worktrees made before this change have no record and stay.
