# Flow

Read before you touch the Flow tab of the bottom panel or a Flow editor tab, its graph, its watches or its workers.

- Watches are keyed by follower, not by pane: the panel and each Flow editor tab follow their own pane.
  A Flow editor tab provides its own `Subagents` instance and stops the watch when it is destroyed.
- A terminal started by the pane stays as a `closed` node, with what was last seen, after it leaves the snapshot.
  No transcript is read for started terminals, and their own Flow is not nested.
- A terminal's own run wins over its agent: a script's workers run as agents in the script's terminal, so detecting an agent says nothing about whose flow is wanted.
  After the run ended, a later agent status change is the only sign that the user went on with an interactive agent.
- A worker node can be expanded only for `claude` or `copilot`, on a run of this computer, when a session with the worker's `handle` was recorded.
- Each expanded worker has its own child injector, so its watch ends on collapse, when the worker leaves the shown run and when the view closes.
  Nothing is stored: a reopened view starts collapsed.
