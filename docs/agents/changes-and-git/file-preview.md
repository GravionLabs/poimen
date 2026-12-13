# File preview tab

Read before you touch the preview tab, its Markdown, table or image rendering, or find and go to line in an editor.

## Tab

- At most one pinned tab per file; two open files with one name get the parent directory in the title.
- A plain click on a terminal file link opens nothing new; the preview is in the link menu.
- The watch is on the parent directory, so a replace through rename is seen.
- Local files only, no files of machines.

## Markdown and diagrams

- Diagrams render only in the rendered mode of the preview; GitHub bodies show the code.
- Mermaid runs with `securityLevel: 'strict'` and `htmlLabels: false`, with the theme and security keys in its `secure` list so a diagram cannot change them, and the SVG is sanitized.
- The diagram theme is derived from the `--term-*` tokens and renders again after a theme change.

## Tables

- The parser keeps malformed quotes as text.
- There is no virtualization: above the row or cell limit only the source shows, and the header says why.
  The cell limit is checked before short records are filled up.

## Images

- An image shows from a `blob:` URL in an `<img>`, so SVG scripts never run and no markup enters the page: never inline it.
- The content has to fit the extension, else the text and binary rules apply.
- `tauri.conf.json` sets no CSP; a policy added later needs `blob:` in `img-src` (a Rust test checks it).

## Editor keys

- Replace is `CmdOrCtrl+Alt+F`, not Cmd+H, which is Hide in the macOS menu.
- The global `find` is another action, `CmdOrCtrl+Shift+F`.
- Escape closes the find panel and passes on only without one.
