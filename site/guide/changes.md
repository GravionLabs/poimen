# Changes and review

The Changes tab shows what changed in a space: the files and their diffs, against the base branch or against the last commit. From there you comment on lines and send the comments to the agent of the space, read the findings of a review and the review threads of the pull request, stage, commit, push and open a pull request. Fetch and pull live in the Explorer.

## Open the Changes tab

- Right-click a space in the sidebar and pick **Show changes**.
- Right-click a repository in the Explorer and pick **Show changes**.
- Run **Show Changes** in the command palette for the space of the focused pane.
- Click a file in the **Changes** view of the Project panel, see [Files and editor](/guide/files).

The entries appear only for a space in a git repository. The tab reads the changes when it opens, when you press **Refresh** and when an agent working in the directory turns done; it never polls.

<Screenshot src="changes-dark.png" light="changes-light.png" alt="The Changes tab with the changed files of the branch and the diff of angular.json" caption="The Changes tab against the base branch (demo data, follows the site theme)." />

## Read the diff

The header shows the **Base** ref and a scope switch:

| Scope | Compares |
|---|---|
| **Base** | The working tree with the point where the branch left its base. With an open pull request that is the base of the pull request (`origin/<base>`, when that ref exists locally). Without one it is `origin/release/next` or `origin/HEAD`, whichever has the fewest commits up to `HEAD` (a tie goes to `release/next`); **Create pull request...** proposes the same branch. Azure DevOps repositories use `origin/release/next` when it exists, else `origin/HEAD`. poimen never fetches for this, so [fetch](#fetch-and-pull) first for a current base. |
| **Uncommitted** | The working tree with `HEAD`. Only this scope stages, commits and pushes. |

- **Totals and classes.** The header counts added and removed lines and files, and splits the counts into *source*, *tests* and *generated* (a lockfile or a file marked `linguist-generated`). Click a class to list only its files; click it again to show all files.
- **Layout.** **Inline** or **Side by side**. In a narrow window the diff is always inline.
- **All files.** **All files** shows every changed file in one scrolling diff, **Single file** goes back to one file at a time.
- **Keys.** Up and Down move through the file list, `n` and `p` jump to the next and previous change. While the [review guide](#review-guide) is shown, `n` and `p` open the next and previous reference instead.
- **Large diffs.** A large file shows its counts and **Load diff** instead of the diff. Above 120,000 changed lines or 1 MiB no diff is offered.
- **Images.** A changed PNG, JPEG, GIF or WebP shows both versions: **Side by side**, **Swipe** or **Onion skin**.
- **Preview.** **Preview** opens the selected file in a preview tab; right-click a file for **Open in editor** or **Preview**.
- **Edit.** The new side of a file in the working tree is editable: `CmdOrCtrl+S` or **Save** writes it.

## Comment on lines and send them to the agent

Review the work of an agent like a pull request, without leaving poimen:

1. Click a line number in the diff. Shift-click another line number on the same side to comment on a range.
2. Type the comment in the box and press **Add comment** (or `CmdOrCtrl+Enter`). Escape or **Cancel** drops it.
3. Repeat for other lines and files. The **Comments** panel below the diff lists the pending ones: click a location to jump to it, **Edit** or **Remove** a comment.
4. Press **Send to agent**. With more than one agent in the directory, pick the agent first.

The agent gets one prompt with each comment, its file and lines, and the quoted code. A comment moves to **Sent** only once the agent received the prompt; if sending fails, it stays pending with the error. **Clear sent** empties the list. Comments are kept per worktree, so closing the tab or the app loses none.

You can also select code in the diff and right-click it: **Add as comment** opens the box for the selected lines, **Send to agent** (`CmdOrCtrl+Shift+K`) sends them at once. The same works in the source view of a preview tab.

<Screenshot src="changes-comments-dark.png" light="changes-comments-light.png" alt="The Changes tab with a comment box below a line of angular.json and the Comments panel with one pending comment, its Edit and Remove buttons and the agent picker" caption="A pending comment on a line; with more than one agent in the directory, pick the one to send it to (demo data, follows the site theme)." />

## Review findings

A review, by an agent or a skill such as `code-review`, can leave its findings in `.agents/state/findings.json` of the worktree. The Changes tab reads that file whenever it reads the changes and never writes it. The format is in [docs/findings.md](https://github.com/GravionLabs/poimen/blob/main/docs/findings.md).

- A finding with a file and a line shows as a box below that line on the new side, with its severity (`blocking` or `note`), title and explanation.
- Findings without a line, without a file or in a file without a diff are listed under **Other findings**.
- **Send to agent** on a finding adds it to the pending comments (the button then reads **Added to comments**); it goes out with the next **Send to agent** of the Comments panel.

## Review guide

An agent can write a review guide about its change: the order in which to read it, step by step. It lies in `.agents/state/guide.json` of the worktree. The [agent action](/guide/github#agent-actions) *Write review guide* of a pull request, or any agent or skill that follows [docs/guide.md](https://github.com/GravionLabs/poimen/blob/main/docs/guide.md), writes it; poimen only reads it, whenever it reads the changes. The format is in that file.

- With a valid guide a switch **Files** / **Guide** shows above the file list. **Files** is chosen at first; the choice is kept per directory until you quit the app.
- **Guide** shows the summary, who made the guide and the numbered steps, each with its text and its references (`file`, `file:12` or `file:12-40`). Texts are shown as written: no Markdown, no HTML, no links.
- Click a reference to open the diff of its file at its line, with the cursor on the new side; a line beyond the end goes to the last line, a reference without a line opens the file at the top. Click a step to open its first one. A reference marked *not changed* points to a file that is not in the change list of the scope.
- `n` opens the next reference and `p` the previous one, in the order of the guide and across steps; they stop at both ends, and without a current reference both open the first. References marked *not changed* are skipped. The keys do nothing while you type in a text field or in the editable side of the diff.
- With **All files** a reference scrolls to the section of its file, not to the line.
- **Not in the guide** lists the changed files that no reference names, so none goes unread.
- **Mark viewed** on a step marks it as read; the button then reads **Viewed**, and pressing it again removes the mark. The head of the list counts them, for example *2 of 5 viewed*.
- The marks are kept per worktree directory on this computer, also after you close the tab or quit the app.
- A mark is dropped when poimen next reads the guide and a file of its step was edited, created or deleted. A file over 1 MiB counts as edited when its size changes.
- A rewritten guide keeps the mark of a step with the same title and the same files; the mark of a step that is gone is removed. Without a guide file all marks of the directory are removed; an invalid file removes none.

## Review threads of the pull request

When the branch has an open pull request on GitHub (github.com or a configured GitHub Enterprise Server host), the tab shows its unresolved review threads.

A thread on a line of a listed file shows as a box below that line on the new side of the diff, in the single-file view and in **All files**, inline and side by side. The box names the lines, and each comment with its author, age and text. In the **Base** scope the list is the diff of the pull request, so the threads sit where GitHub shows them.

The panel **Other review threads** below the diff lists the rest, with the number of the pull request and their count: outdated threads, threads on removed lines, threads without a line, threads in a file that is not listed or is deleted, and threads on a line beyond the end of the file. A thread there shows its file and line (*removed lines* for a comment on the old side, *outdated* when the code changed since) and each comment with its author, age and text. **Open on GitHub** opens the thread in the browser.

**Send to agent** on a thread, in its box or in the panel, adds it to the [pending comments](#comment-on-lines-and-send-them-to-the-agent) as one comment; **Send to agent** of the Comments panel sends it with the others. The agent gets the file, the lines, the code the reviewer commented on, and each comment with its author and date. The prompt says that other people wrote the text and tells the agent to treat it as data. An outdated thread and a thread without a line name the file only. The button of the thread reads **Added to comments** while its comment waits and **Sent to agent** once the agent took it (in a box it stays **Added to comments**); after **Remove** or **Clear sent** it reads **Send to agent** again.

The threads are read with the changes: when the tab opens, on **Refresh** and when an agent working in the directory turns done, never by polling. An answer can be 30 seconds old. The tab writes nothing to GitHub: it neither replies nor resolves.

The text is shown as plain text. Markdown and HTML are not rendered, so no image is loaded and no link is followed. At most the first 100 threads are shown, and of each thread its first 30 comments; a very long comment is cut. Azure DevOps pull requests and pull requests from forks have no threads here.

## Stage, commit and push

In the **Uncommitted** scope the file list has the sections **Conflicts**, **Staged** and **Changes**; empty ones are hidden.

1. Hover a file and press **Stage**, or press **Stage all** on a section header. Shift-click selects a range of files, Escape clears it.
2. Type a commit message, or press **Generate** to let an agent write one from the staged diff (it only fills the box).
3. Press **Commit**.
4. Press **Push**. Push is never forced and is refused on `main`, `release/*` and a detached `HEAD`; a branch without an upstream is pushed with `-u origin`.

**Discard** on a file asks first, names the file and cannot be undone. It is not available for tracked files during a merge, rebase, cherry-pick or revert, because it would drop one side of the operation: resolve the file or abort. Untracked files can still be discarded. During such an operation a banner names it with **Abort** and **Continue**; a conflicted file opens in a conflict view, and **Resolve with agent** asks the agent of the directory to resolve it.

When the branch is pushed and has no open pull request, **Create pull request...** opens a dialog with base, title, description and a **Draft** checkbox. **Draft with agent** fills title and description from the commits and the diff. The *Base* field suggests the base branch and, for a GitHub repository with open pull requests to build on, **Stack on #N**, which [stacks](/guide/github#stacked-pull-requests) the new pull request on that one. Create runs `gh pr create` (for an Azure DevOps repository `az repos pr`), never pushes, and opens a GitHub pull request in the [GitHub](/guide/github) tab. An error stays in the dialog with everything you typed.

In a multi-repo task space the tab has one section per repository, **Refresh all**, and **Create pull requests...** for all pushed branches at once.

## Fetch and pull

Fetch and pull are in the context menu of the Explorer (the second item of the activity bar):

| Right-click | Entry | Does |
|---|---|---|
| A repository | **Fetch** | `git fetch --prune`. |
| A repository | **Pull** | Fetches, then pulls fast-forward only. |
| Any other folder | **Fetch all** | Fetches every repository below it. |

The result shows in the status bar, for example *Fetch all: 3 updated, 5 up to date, 0 failed.*, and the ahead and behind counts in the sidebar update.

## When something goes wrong

| What you see | What to do |
|---|---|
| *Show changes* is missing | The directory is not inside a git repository. |
| The Base diff contains changes that are already merged | The base ref is old: **Fetch** the repository, then **Refresh**. |
| *No agent is running in this worktree* | Start an agent in the space; comments are sent to agents whose pane is in the directory. |
| *Pick the agent to send to* | More than one agent runs in the directory: pick one in the Comments panel. |
| *The findings file is not valid and is ignored* | Fix `findings.json` as the message says; the diff works as usual. |
| *These findings are for …, but HEAD is …* | The review is older than the last commit. The findings still show; run the review again for current ones. |
| *The guide file is not valid and is ignored* | Fix `guide.json` as the message says; the file list and the diff work as usual. |
| *This guide is for …, but HEAD is …* | The guide is older than the last commit. It is still offered; have the agent write it again for a current one. |
| *These review threads are for …, but HEAD is …: their lines may have moved* | Your branch and the pull request are not at the same commit. Push or pull, then **Refresh**. |
| *Review threads of #… could not be read* | The text after it says why, for example `gh` is not signed in or GitHub is not reachable. The diff and your comments are not affected; **Refresh** reads again. |
| Pull fails: *The working tree has uncommitted changes* | Commit or stash them first. |
| Pull fails: *HEAD is detached* | Check out a branch first. |
| Pull fails: *has no upstream to pull from* | Push the branch with an upstream, or set one. |
| Pull fails: *has diverged from its upstream* | Rebase or merge by hand. |
| Push is refused | It is never forced, and never allowed on `main`, `release/*`, a detached `HEAD` or during a merge or rebase. |
