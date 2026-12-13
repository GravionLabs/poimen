# Layouts and templates

Read before you touch named layouts, space templates, the Layouts page or layout import and export.

- The layout precedence is project file, then the deprecated herdr layout file, then the user config (a template before `spaces.layout`), then the default.
- Both shapes are read, the older `panes[]` and tabs; only the deprecated file stays `panes[]`.
- Unnamed or repeated leaf names get a generated unique name when tabs are flattened to panes.
- Among matching templates, `dir` and `remote` beats `remote` only, which beats `dir` only; then the longest path-segment prefix of `match.dir` wins.
  Paths compare case-insensitively on Windows and macOS.
- A task's `root_command` wins over the template's agent.
- In the space overview a preset changes only when its tabs are edited.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0011](../../adr/0011-named-layouts-referenced-by-templates.md): named layouts, referred to by templates.
