# User config, export and import

Read before you touch the loading or writing of `config.json`, or its export and import.

- The user config holds preferences only, never UI state.
- Export and import treat a new key like any other; a key that names this machine (trust, paths) goes into `PER_MACHINE`, which is never exported or written by an import.
- A write changes only the keys it has to (path by path), and falls back to the whole top-level key when the result would not parse as expected.
- Import plans again from the text read right before the write, so a change since the preview is not overwritten.
