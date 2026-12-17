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
- The current milestone is the first with open issues: legacy `x.y.z` titles come before `M<n>` ones, other titles follow by due date (none last), then by title.
