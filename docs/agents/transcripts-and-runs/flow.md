# Flow

Read before you touch the Flow tab of the bottom panel or a Flow editor tab, its graph, its watches or its workers.

- Watches are keyed by follower, not by pane: the panel and each Flow editor tab follow their own pane.
  A Flow editor tab provides its own `Subagents` instance and stops the watch when it is destroyed.
- A terminal started by the pane stays as a `closed` node, with what was last seen, after it leaves the snapshot.
  No transcript is read for started terminals, and their own Flow is not nested.
- Which source Flow and Events show is decided in [ADR 0040](../../adr/0040-scripted-runs-agent-scripts-triggered-runs-and-gh-aw.md) "Which source Flow and Events show"; `src/app/core/flow-source.spec.ts` has its cases.
  1. A pane picked in Flow wins (ADR 0040).
  2. Else the active tab, when it is an agent pane: hook, OSC 7501, or a script tab that runs an agent (ADR 0040).
  3. Else, on a shell tab, the agent of the space active last; the only agent of a space is followed, a space without agents gives none (ADR 0040).
  4. The pane's own run wins over its agent (ADR 0040): a script's workers run as agents in the script's terminal, so detecting an agent says nothing about whose flow is wanted.
     A running run is not replaced by a later agent status change.
     After the run ended, a later agent status change is the only sign that the user went on with an interactive agent.
  5. A pane without a run shows the flow of its current session id, a new one after `/clear`, none before a session is reported (ADR 0040).
  6. Events shows the runs of the space's repository: a picked run stays, also when finished; without a pick a newer running run shows before a finished one (ADR 0040).
- A worker node can be expanded only for `claude` or `copilot`, on a run of this computer, when a session with the worker's `handle` was recorded.
- Each expanded worker has its own child injector, so its watch ends on collapse, when the worker leaves the shown run and when the view closes.
  Nothing is stored: a reopened view starts collapsed.
- `hx-flow` (`@gravionlabs/helix-flow`) fits again whenever a node is added or removed, which would drop the person's zoom and position.
  It has no input for that or for the zoom limits, so `src/app/bottom-panel/flow-keep-view.ts` replaces members of the instance.
  A package update can rename them without a type error: `flow-view.spec.ts` is what notices.
  The same holds for `flow-dots.ts`, which reads the canvas for the dot background, `flow-minimap.ts`, which creates the minimap with the injector of the canvas, and `flow-spacing.ts`.
- `flow-spacing.ts` lays out smaller nodes to get the smaller gaps, so its constants depend on the gaps inside the package (96 and 56).
  `flow-edges.ts` replaces the line type of the package by its name (`hx-flow-route`).
- `hx-flow` makes every node a focusable button; `flow-node-role.ts` takes that from the nodes that open nothing.
- The style overrides in `flow-view.css` are flat on purpose: Angular does not scope CSS nested under `::ng-deep`, and the rules then do nothing.
