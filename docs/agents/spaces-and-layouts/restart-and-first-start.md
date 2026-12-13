# Restart and first start

Read before you touch the rebuild of spaces after a server restart or the seeded defaults.

## Rebuild

- Spaces persist with their `cwd`, but terminals come back only when their PTY host is adopted, so a space can be left without terminals.
  Code that needs a space's directory therefore asks `Space.cwd` before the pane directories.
- A rebuild stores nothing: the layout is resolved again from the directory.
  Unconfirmed it builds only when there is no agent pane, no setup and nothing to trust.
- A space with terminals is never rebuilt.

## First start

- The defaults are written only when the config has neither `spaces.layout` nor `spaceTemplates`.
  An existing installation without both keys is seeded too, so its new spaces use the seeded layout and its default agent instead of the built-in default.
- The flag `defaultsSeeded` lives in the UI state, never in `config.json`.
