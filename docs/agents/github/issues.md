# Issues and milestones

Read before you touch listing, editing, creating or bulk changing issues and milestones.

## Notes

- A body is written only when an uncached read still equals the text the pane loaded (line endings ignored).
  Otherwise the answer is `conflict` and nothing is written, unless the user chose to overwrite.
- A bulk selection is limited to one repository; a failed issue does not stop the rest, and one notification lists done and failed numbers.
- The sub-issue API takes the REST id of the child, not its number.
  Creation and linking are two calls, so a failed link names the issue that was created.
- Leading labels decide only the badge, the level filters and the label suggested for a sub-issue, never the nesting: the tree comes from native sub-issues alone.
  The project file's list applies without trust, because it only changes how labels are shown.
- Icon names are checked in the app, not in `poimen-core`: the closed icon set is the app's, so Rust carries them as text and the settings view reports the unknown ones.
  Default icons are by label name, not part of the default list, so a repository's own list keeps them.
- The issue list reads the pinax store in the shared pinax state directory (owner decision), so the pinax CLI, the skills and poimen keep one copy; only tests use a store of their own.
  A mirror's sub-issue counts differ from GitHub's: a sub-issue in another repository whose state no store knows counts as not completed.
  Open issues get only open linked pull requests (the closing references of the pull request query that already runs); merged and closed ones are read for the closed list only.
- With `github.issueMirror` off the load and write functions get no mirror (`None`), not a mirror that fails: a failing one is logged as unavailable.
- The current milestone is the first with open issues: legacy `x.y.z` titles come before `M<n>` ones, other titles follow by due date (none last), then by title.
