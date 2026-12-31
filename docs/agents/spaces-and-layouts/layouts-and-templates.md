# Layouts and templates

- Both shapes are read, the older `panes[]` and tabs; only the deprecated file stays `panes[]`.
- Unnamed or repeated leaf names get a generated unique name when tabs are flattened to panes.
- A task's `root_command` wins over the template's agent.
- In the space overview a preset changes only when its tabs are edited.

## Decisions

- [ADR 0011](../../adr/0011-named-layouts-referenced-by-templates.md)
