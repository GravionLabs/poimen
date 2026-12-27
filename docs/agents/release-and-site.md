# Updater and site

Self-update and the public site.
Read before you touch these areas.
Notes follow the rules in `docs/agents-md-refs/notes.md`.

- `src-tauri/src/updater.rs`: self-update through `tauri-plugin-updater` (`update_check`, `update_install`; the install checks again and keeps no `Update` of the earlier check, whose URL can be gone; `enabled(CHANNEL, UPDATES)`: an rc build or `POIMEN_UPDATES=off` registers no plugin and hides the update item, the frontend reads `app_updates`).
  Only on a user click, no other network call; frontend `core/updater.ts` (`Updater` state over poimen's `HxUpdateBackend`, provided as `HX_UPDATE_BACKEND`; `HxUpdateService` and `HxStatusUpdate` are not used: the service drops the update after a failed install and reads version and channel synchronously; `angular.json` marks the plugin imports of helix's default backend external, no npm plugin is added) and the status bar (`hx-status-item` with `hxStatusPopover`); `main.ts` provides `provideHxAppInfo` from `app_version`/`app_channel` (`core/app-info.ts`); signing and flow in `docs/updater.md`.
- `site/`: the public site on GitHub Pages (`https://gravionlabs.github.io/poimen/`), Astro Starlight with `@gravionlabs/helix-starlight`, a pnpm workspace member (excluded from the app's oxlint, ESLint and oxfmt).
  The ADRs of `docs/adr/` are not published there.
  How to preview and build it locally is in `CONTRIBUTING.md`, "Site"; the user-facing reference (settings, shortcuts, every view) lives in the guide, not in the README.
  Download links are resolved client-side from the latest release (`site/downloads.ts`, tested).
  Workflow `.github/workflows/pages.yml`: dry-run build on pull requests touching the site or the lockfile, deploy on push to `main`, through `GravionLabs/ci` `pages.yml@v1`.
  The pages stay plain Markdown outside Starlight's docs folder and name `<Screenshot />`, `<Video />` and `<Downloads />` as tags (`site/src/lib/components.mts`).
  Starlight's `<Tabs>` and `<TabItem label>` wrap Markdown: each opening and closing tag stands alone between blank lines, or Markdown does not render what they hold.
  The videos of `<Video />` are rendered in the Pages build into a gitignored `videos` folder of `site/public/`, never committed; without them it shows its poster screenshot.
  It starts by script, not by `autoplay`, because that attribute ignores `prefers-reduced-motion`.
  Published addresses have no trailing slash and no `.html`; `site/tests/site.test.ts` lists them.
  Pitfalls: `build.format: "file"` writes `.html` into every link; Vitest's `BASE_URL` leaks into an Astro build started from a test.
  The home hero shows the app icon (`hero.image`); the app tour is the first block of the page content, below the hero and its feature cards, because beside the hero text (about half the content width) and inside a tab the window is too small to read.
  The splash page is 72rem wide at most, so the 1280×800 recording needs no larger size.
  A change of the look goes to GravionLabs/helix, not into local CSS.
  The home page (`site/index.md`) and `README.md` share the pitch: the hero line and tagline say what the README says, and the six feature cards are the six points of "Why poimen", each cut to one line; a change to one goes into the other.
- **Guide (#1898).**
  The guide follows the Nixe site: `site/guide/index.md` is a tour of the window, `site/guide-sidebar.ts` groups the pages (Start, Spaces and terminals, Agents, GitHub and runs, Elsewhere, Reference).
  `site/tests/guide.test.ts` fails when a page in `site/guide/` is missing from the sidebar or shows no `<Screenshot>`; `site/tests/screenshots.test.ts` fails when a picture is missing or has no light variant or alt text.
  A new page: add it to the sidebar, give it a screenshot (a view in `scripts/screenshots/views.mjs`), steps where the user does something and a "When something goes wrong" table where it applies; check every label against the code.
- **Screenshots (#1109).**
  `pnpm screenshots [view...] [--out dir]` writes `site/public/screenshots/<view>-<light|dark>.png` without Tauri: headless Chromium (the Playwright setup of `scripts/browser/playwright.mjs`, #1020) opens the app built with `ng build -c demo`, served as `poimen:serve:demo` on port 1422.
  That configuration swaps `src/app/core/tauri.ts` for `src/demo/tauri.demo.ts` (`fileReplacements`), so a `DemoBridge` answers every command, event, channel and dialog call of `TauriBridge`; it is not in the production bundle.
  Layout: `src/demo/kit/` is generic (answer registry, event emit, `DemoChannel`, the failure on an unanswered command) and imports nothing from the app; `src/demo/poimen/` has the demo data (`data.ts`, times count back from `NOW`) and the answers (`demo.ts`); `scripts/screenshots/views.mjs` lists the views and the clicks before each.
  Rules: a command with no answer fails the run and names the command (`window.__demoFailures`), also in a view that swallows the error; the clock is fixed (`TIME`), animation is off (`reducedMotion`), the window is 1280×800, xterm's cursor is hidden by the canned bytes; two runs give identical files (compare with `cmp`).
  Add a view: put its data in `data.ts`, answers in `demo.ts`, an entry in `views.mjs` that waits for what it shows (`terminalShows` for a terminal: a canvas has no text), run it, look at `tmp/shots/failed-<view>-<theme>.png` when it fails, then use the image in a guide page with `<Screenshot src light>`.
  `POIMEN_DEMO_PORT=<port>` moves the demo server when another app's demo holds 1422 (a server that answers on the port is reused as is, so it must be poimen's).
  Redo the images after every UI change: `pnpm screenshots`, check `git diff --stat site/public/screenshots`, commit.
  `flow-subagents-*.png` is not produced by the script (a transcript of subagents is not in the demo data yet) and keeps its capture of 4 November.
  Single components come from `pnpm fixtures:shot` (#1020); use it where a page shows one component.
- **Console video.**
  `pnpm videos:console` (`scripts/videos/console.sh`) renders `site/tapes/console.tape` with vhs against a throwaway server that `scripts/videos/console-env.sh` starts in a temporary directory.
  The tape reaches that server only through `POIMEN_SOCKET` inherited by vhs's shell, so it runs `console-env.sh tui` (which refuses without it), never a bare `poimen`.
  The server and the TUI get a `HOME` of their own: the server reads layouts, trusted projects and harnesses from `~/.config/poimen`, and `--trust` would write the user's file.
  `demo-agent.sh` reports idle until the `tui` step creates the go file, so the schedule starts with the recording and not with vhs's slower browser start.
  `pnpm screenshots:console` (`scripts/videos/console-stills.sh`) writes the committed stills `console-tui-*` (also the video's poster) and `console-cli-*` from a tape it generates per theme, Catppuccin Mocha for dark and Latte for light; redo them after a change of the TUI's look.
  The CLI still answers the api agent's question with `poimen send`, so the tape types fast: the agent stops waiting after 8 s.
  A `server.shutdown` right after the space was created can leave a PTY host waiting for its orphan timeout; `stop` ends such a host by the pid in its log, and SIGTERM leaves its endpoint file behind, so count hosts by process, not by endpoint.
