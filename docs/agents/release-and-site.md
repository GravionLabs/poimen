# Updater and site

## Updater

How it works is in `docs/updater.md`.

- It goes to the network only on a user click.
- `angular.json` marks the plugin imports of helix's default update backend external, so no npm plugin is added.

## Site

- The user-facing reference (settings, shortcuts, every view) lives in the guide, not in the README.
- The pages stay plain Markdown outside Starlight's docs folder and name `<Screenshot />`, `<Video />` and `<Downloads />` as tags (`site/src/lib/components.mts`).
- Starlight's `<Tabs>` and `<TabItem label>` wrap Markdown: each opening and closing tag stands alone between blank lines, or Markdown does not render what they hold.
- `build.format: "file"` writes `.html` into every link, and Vitest's `BASE_URL` leaks into an Astro build started from a test.
- The app tour is the first block below the hero and its feature cards, because beside the hero text and inside a tab the window is too small to read.
- A change of the look goes to GravionLabs/helix, not into local CSS.
- The home page (`site/index.md`) and `README.md` share the pitch: the six feature cards are the six points of "Why poimen", each cut to one line; a change to one goes into the other.
- A guide page has steps where the user does something and a "When something goes wrong" table where it applies; check every label against the code.

## Pictures and videos

- `flow-subagents-*.png` is not produced by `scripts/screenshots.mjs`: a transcript of subagents is not in the demo data yet.
- In `scripts/screenshots/views.mjs` a terminal is waited for with `terminalShows`: a canvas has no text.
- `POIMEN_DEMO_PORT=<port>` moves the demo server when another app's demo holds 1422: a server that answers on the port is reused as is.
- The tape of the console video runs `console-env.sh tui`, never a bare `poimen`, which would reach the user's server.
- The api agent of the console video stops waiting after 8 s, so the tape types fast.
- A `server.shutdown` right after the space was created can leave a PTY host waiting for its orphan timeout; `console-env.sh stop` ends such a host by the pid in its log.
  SIGTERM leaves its endpoint file behind, so count hosts by process, not by endpoint.
