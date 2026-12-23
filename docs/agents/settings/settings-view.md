# Settings view and its pages

Read before you touch the settings tab, add a setting or change a settings page.

## Frame

- The tab only hosts helix-app's `hx-settings-view`: search, tree and breadcrumb are helix's, pages live in `HxSettingsRegistry`.
- Page templates are static `@ViewChild`s, because helix reads them in the first change detection, before a signal query has a value.
- The search reads labels, descriptions and `keywords`, not the template or a section description, so a `custom` item needs the texts of its template as keywords.
- When a page id goes away, `registry.retire(old, new)` in the registration file of the page that took over.
- helix marks only labels on a search hit, so `styles.css` outlines custom content.

## Items

- A simple switch is a `toggle` item that saves on change; a failed write puts it back and shows the error in the page.
- Lists and editors are `custom` items with their own Save button.
  A list whose Add and Remove each make one validated write (Sandbox > Hosts) saves per entry: there is no draft to lose, and a Save button would only add a step.
- A form with its own Save button keeps its unsaved values in `core/editor-drafts.ts`, never in a component field: helix destroys a page when the user leaves it.
  A kept draft can be older than the entry, so it remembers the entry it started from and is never written over a changed one.
- A number whose intermediate values do harm is a `custom` item with a native input that saves on `change`.
  A `hx-input-number` saves every key and clamps to `min`, so typing a new history limit would drop history down to the first digit.
- The Agents page holds the switch `agents.crossSpaceStarts` of ADR 0041; its agent limit is labelled "agents started without asking".

## Layout

- `settings-view.css` styles only the host of `SettingsView`; a child component that used it had its text clipped and squeezed.
- Custom pages share `editor-base.css`, listed before the component's own file.
- Pages with tables or editors set `wide: true`; a test checks the widths.
- A spec that renders these editors clears `styleUrl` and `styleUrls`.
- A page reflows in a narrow view under the class `settings-narrow` of `app-settings-view`.
  `:host-context` reaches it only from a component rendered inside the view: the templates of the `*-settings` registration components render there but belong to siblings of it, so their rules are container queries: `@container settings-view (width < 640px)` stands for the class.
- Look at the pages without Tauri: `ng run poimen:serve:demo`, then `scripts/browser/playwright.mjs` (`withBrowser(TARGETS.demo, ...)`).

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0041](../../adr/0041-agents-started-without-asking-worktree-workers-other-spaces-and-cleanup.md): "Starts in another space" and "Limit, count and visibility".
