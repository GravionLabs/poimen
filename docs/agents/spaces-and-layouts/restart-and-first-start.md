# Restart and first start

## Rebuild

- Spaces persist with their `cwd`, but terminals come back only when their PTY host is adopted, so a space can be left without terminals.
  Code that needs a space's directory therefore asks `Space.cwd` before the pane directories.
- A rebuild stores nothing: the layout is resolved again from the directory.
- A space with terminals is never rebuilt.

## First start

- An existing installation with neither `spaces.layout` nor `spaceTemplates` is seeded too, so its new spaces use the seeded layout and its default agent instead of the built-in default.
- The flag `defaultsSeeded` lives in the UI state, never in `config.json`.
