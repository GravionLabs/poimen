# Limit settings and the start gate of the app

Read before you touch the `limits` settings or add a path that starts an agent.

- `limits.startGate`, `limits.pause` and `limits.signal` are parsed in `poimen-core`; the app only adds its warnings.
- The gate reads the file at each start, the server reads pause at each pause hook poll and signal at each limit sweep, so none needs a restart.
- `startGate.sevenDay` also gates the monthly premium requests of Copilot.
- `pause.enabled` also decides whether `integration install claude` writes the pause hook.
- The app gates with the readings of the server the agent starts on and the thresholds of this computer.
- Every start path the user asks for awaits `StartGate.confirm` before it creates anything, and a new one has to as well.
- Templates, layouts, hibernation resume and `agent_prompt` are not gated.
- A failing gate call counts as no reading.
- How gate, pause and signal work: [`backend-and-server/limits.md`](../backend-and-server/limits.md) and [`agents-and-hooks/limits.md`](../agents-and-hooks/limits.md).

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0033](../../adr/0033-limit-aware-pause-per-harness-account.md): limit-aware pause of agents per harness account.
