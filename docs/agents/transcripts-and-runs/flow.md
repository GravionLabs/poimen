# Flow

- Watches are keyed by follower, not by pane: the panel and each Flow editor tab follow their own pane.
  A Flow editor tab provides its own `Subagents` instance and stops the watch when it is destroyed.
- A terminal started by the pane stays as a `closed` node, with what was last seen, after it leaves the snapshot.
  No transcript is read for started terminals, and their own Flow is not nested.
- Which source Flow and Events show is decided in [ADR 0040](../../adr/0040-scripted-runs-agent-scripts-triggered-runs-and-gh-aw.md) "Which source Flow and Events show"; `src/app/core/flow-source.spec.ts` has its cases.
- A worker node can be expanded only for `claude` or `copilot`, on a run of this computer, when a session with the worker's `handle` was recorded.
- Each expanded worker has its own child injector, so its watch ends on collapse, when the worker leaves the shown run and when the view closes.
  Nothing is stored: a reopened view starts collapsed.
- `hx-flow` (`@gravionlabs/helix-flow`) fits again whenever a node is added or removed, which would drop the person's zoom and position.
  It has no input for that or for the zoom limits, so `src/app/bottom-panel/flow-keep-view.ts` replaces members of the instance.
  A package update can rename them without a type error: `flow-view.spec.ts` is what notices.
  The same holds for `flow-minimap.ts`, which creates the minimap with the injector of the canvas.
- The look is that of `hx-flow`: grid, distances, line routes, node box, sign and line styles, also the motion of a running line.
  What a node is and what state it is in are apart: `flow-kinds.ts` gives the tone, icon and word of a kind (`docs/STYLEGUIDE.md`, "Flow nodes"), `flow-view.ts` the state of a node and of the line to it.
  A closed terminal with a running last status is `open`, so no line moves to it.
- Do not set the distances closer than the package's: the way points of its lines count on them.
- `hx-flow` makes every node a focusable button; `flow-node-role.ts` takes that from the nodes that open nothing.
- The global `@foblex/flow` theme is not part of the build (`flow-theme.spec.ts`): its selectors beat some of the package's.
  `flow-view.css` still overrides or adds these: the text size of the app; the package's toolbar, hidden for the one of the view; the pointer cursor, only on a node that opens something; the color of the kind word, the tone mixed to 55% with the text color and the plain text color for a neutral kind, because the plain tone misses AA as small text on some color schemes (`flow-theme.spec.ts`); a closed terminal, faded; the box, nodes and view of the minimap, which the package does not style.
  The rules are flat on purpose: Angular does not scope CSS nested under `::ng-deep`, and the rules then do nothing.
