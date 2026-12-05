# ADR 0029: Multi-repo task spaces and repository groups

- Status: Accepted
- Date: 2026-12-05
- Issues: #1435, Feature #1434
- Builds on: [ADR 0008](0008-remote-machines-over-ssh.md), [ADR 0025](0025-worktree-workers-open-in-the-calling-space.md), [ADR 0027](0027-remove-the-worktrees-of-finished-workers.md), [ADR 0028](0028-user-defined-status-of-a-space-and-a-space-board.md)
- Relates to: [ADR 0018](0018-scoped-write-grant-and-lead-runs-for-orchestration.md)

## Context

A space is one directory (`docs/glossary.md`), usually one repository or one worktree of it. Work that spans repositories (an API and its client, a library and its apps) exists only as a lead run (ADR 0018): one space per repository, a plan in `record_run`, and the lead moves between them. No space holds one task over several repositories, so one agent cannot read or edit them side by side, and the changes, pull requests and cleanup of such a task are tracked by hand.

The comparison with Orca (stablyai/orca, commit dd9380bc057, 2026-11-27) found, as context:

- **Project groups** (`src/shared/project/groups/project-group-types.ts`): a named list of repositories the user keeps, shown as a group in the sidebar.
- **Folder workspaces** (`src/shared/folder-workspaces/folder-workspace-types.ts`): a workspace is a plain parent folder that holds the repositories; the agent starts in that folder.
- **Repo worktree create** (`right-sidebar/folder-workspaces/folder-workspace-repo-worktree-create.ts`): a repository can be added to a folder workspace as a worktree; it is optional, the folder may also hold plain clones.
- **Worktrees model** (`docs/site/content/docs/model/worktrees.mdx`): a worktree is the unit of work and of cleanup; a folder workspace has none of its own.
- Orca keeps the list of repositories in the app, not in the folder, and has no per-repository branch rule: the user names each branch.

## Decision

A **multi-repo task** is one space whose working directory is a **task folder** with one git worktree per repository, all on the same branch name. Agents see the other repositories as sibling directories.

### Working directory (the options)

- **(a) Task folder as cwd (decided).** `<tasksDir>/<task>/<repo>` per repository; the space's directory is `<tasksDir>/<task>`. Every agent harness starts in a directory that holds all repositories, so `ls`, search, relative paths and file-tree views see all of them with no harness feature. A repository is changed, committed and pushed in its own directory with plain git. `--add-dir` (Claude; the Copilot and OpenCode equivalents) is used only where an agent must reach a path outside the folder (a shared package outside the task, a reference repository), never as the way the task's repositories are made visible.
- **(b) Main repository as cwd plus `--add-dir`.** One repository is "the" repository, the others are added. Rejected: it makes one repository special without the task being so; harnesses differ in the flag and in how they trust and index added directories; the Changes tab, the file tree and hooks (cwd-based) see only the main repository; a harness without the flag cannot do it at all.
- **(c) Orca's parent folder without worktrees.** The cwd is a folder of plain clones. Rejected: two tasks on the same repository collide in one checkout, the branch is whatever is checked out, and cleanup cannot tell what belongs to the task. It is the shape ADR 0025 and 0027 moved away from.

(a) keeps the unit of ADR 0025 and 0027, the worktree, and only adds a folder above it.

### Where the task folder lives

- `tasksDir` in the user config (`~/.config/poimen/config.json`), a directory path (a leading `~` is the home). Default: `.poimen-tasks` beside the first path segment of `reposDir` before `{owner}` (`~/Source/.poimen-tasks`), so it is on the same file system as the clones and apart from a clone's own worktrees (`.claude/worktrees`, ADR 0025). A setting changes it; it applies per machine like `reposDir` (ADR 0008).
- The folder name is the task name made safe as a directory name, made unique with a numeric suffix. Each `<repo>` directory is a worktree of the clone `repo.ensure` returns for `owner/repo` (two repositories with the same name get `<owner>-<repo>`).
- The main clones stay under `reposDir`; the task folder never holds a clone.

### The record of a task's repositories

The server owns it (rule: the backend owns state). The space carries `repos: [{owner, repo, path, branch, base}]` as a server-owned field next to the space's status (ADR 0028), stored in the space store of `poimen-server`. A marker file in the task folder (`.poimen-task.json`, same list) lets a server that lost its store find the folder again and lets `poimen` on a remote machine list tasks; the store is authoritative when both exist. The app and the console read the list from the space snapshot; neither stores it. `space.create` takes `repos[]` additively (protocol version unchanged, an older server answers `invalid_params`/`unknown_method`), and `space.add_repo`/`space.remove_repo` change it later. Adding a repository creates its worktree on the task's branch; removing one never deletes a worktree with changes.

### Per repository: changes, pull requests, cleanup

- **Branch.** One branch name for the task, created in every worktree from that repository's default branch (or the base the user gives per repository).
- **Changes tab.** Lists the repositories of the task, each with its own changes, line comments and findings; git runs in the repository's directory (`changes_git::run_git`).
- **Pull requests.** One per repository, opened and tracked separately; the space shows one row per repository (state, checks). A task is done when each repository is merged or has no commits of its own. No cross-repository merge order is enforced; the user or a lead decides.
- **Cleanup.** The rules of ADR 0027 and "Clean up merged tasks" apply per worktree: the task folder is removed only when every worktree in it is removed, nothing is forced, and a worktree that stays keeps the folder and gives the reason (`worktree_kept`). A trusted `teardown` runs per repository.
- **Hooks and sessions** are cwd-based, so agent status and transcripts still attribute to the task space (cwd inside the task folder); a run's origin (`repo`) is the repository of the directory the agent worked in, as now.

### Repository groups

- `repoGroups[]` in the user config: `{name, repos: ["owner/repo", …]}`; a repository may be in several groups. Entries are `owner/repo` and resolve to the clone under `reposDir` (the path of `repo.ensure`); a group never stores a path.
- The sidebar shows a group as a section of the repositories' spaces; starting a task from a group preselects its repositories in the new-task dialog, the user may change the list.
- Groups are the user's list; they are not discovered. #318 (source roots: the directories poimen scans for repositories, with Fetch all) supplies the repositories a group may name; a group does not change what is scanned, and removing a root does not edit a group (an entry without a clone is shown as "not cloned" and `repo.ensure` clones it on start).
- Unknown or invalid entries are settings warnings, like `machines[]` (ADR 0008).

### Relation to lead runs and `record_run`

A lead run (ADR 0018) coordinates several spaces, each with its own agent and grant. A multi-repo task is one space with one agent (or several workers in the same folder) and needs no grant to reach its own repositories. They combine: a lead may start a multi-repo task as a member, and its `record_run` member then names the space (and its repositories in `origin`, one entry per repository) instead of one space per repository. `record_run` does not change; a task space is not a run, and the run files stay in the event directory.

## Consequences

- A space may now have several repositories; code that assumes one root (Changes, the file tree, Open PR, git sync) must take the repository from the entry, not from the space's directory. The sibling PBIs of Feature #1434 do this.
- The protocol gains additive fields and methods; nothing is removed.
- Disk use is one worktree per repository and task; ignored files go with the worktree (ADR 0027).
- A harness that does not trust the parent directory asks once for the task folder; poimen's trust (`trustedProjects`) is per repository root, so the project file of each repository is read at its own root.
- Remote machines are not covered: a task on a machine is a later decision.
- Orca's optional plain clones in the folder (c) are not supported; a repository is always a worktree.
