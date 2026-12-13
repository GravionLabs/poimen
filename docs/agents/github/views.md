# The GitHub tab

Read before you touch the GitHub tab, its filter, the detail panes or how Markdown bodies are rendered.

## Notes

- Bodies are untrusted: `github/markdown.ts` is the only Markdown renderer and always sanitizes (DOMPurify, pinned exactly).
- The repository filter and the collapsed repositories are shared by the three pages.
- The repository picked in the filter is always shown expanded, without changing the stored collapsed set.
- Collapsing a repository deselects its pull requests and unmarks its issues, so no action hits a hidden row.
  Opening an entry or creating an issue or milestone expands its repository.
