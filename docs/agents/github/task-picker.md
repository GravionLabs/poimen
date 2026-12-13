# Task picker

Read before you touch the task picker or starting a task for an issue.

## Notes

- The picker only returns the choice; starting the task is separate.
- A list that fails to load must still let the user type an issue number.
- A task on a remote machine clones, creates the worktree and the space through that machine's server; the first failed step names machine and step and stops.
  An untrusted project file is an error there, and no local path is checked.
- The issue list and the plan of a remote task stay local.
- A modifier click on an issue link in a terminal opens the picker only when the link belongs to the `origin` of the pane's directory; otherwise it opens in the browser.
