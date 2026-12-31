# Task picker

## Notes

- The picker only returns the choice; starting the task is separate.
- A list that fails to load must still let the user type an issue number.
- A task on a remote machine clones, creates the worktree and the space through that machine's server; the first failed step names machine and step and stops.
  An untrusted project file is an error there, and no local path is checked.
- The issue list and the plan of a remote task stay local.
- A task from a work item is not offered on a machine because `repo.ensure` locates a clone by GitHub owner and name.
- A modifier click on an issue or work item link in a terminal opens the picker only when the link belongs to the `origin` of the pane's directory; otherwise it opens in the browser.
  A work item link is compared by organization and project, not by repository, because a work item belongs to a project.

## Item links

- The prompt of an item link holds only the checked repository and numbers; a title or branch in it would let GitHub text steer the agent.
- Everything before the click only reads: `repos::locate`, never `ensure`, which clones and fetches.
- The dialog takes a text or a parsed target, so whoever receives a `poimen://` link (the system, the command line) only hands over the text to `ItemOpener.openText`.
- A link of the system waits in the backend and the event carries no text: the webview may not listen yet when a link starts the app, and taking it is what makes it open only once.
- The reason of a refusal can quote the link, so it goes to the user but not into the log.
- A pull request from a fork is refused, although `pr_worktree` could check it out: a link must not bring the code of a stranger under an agent.
