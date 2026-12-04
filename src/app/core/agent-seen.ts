import { Injectable, inject } from "@angular/core";
import { agentSeen } from "./agent-board";
import type { Terminal } from "./snapshot";
import { TauriBridge } from "./tauri";

/**
 * Acknowledges a finished agent the user is looking at (#1369): the server keeps the mark
 * (`terminal.mark_seen`), so the Done lane of the agent board and every other client agree. The
 * app only asks; the snapshot that comes back is what changes the lane.
 */
@Injectable({ providedIn: "root" })
export class AgentSeen {
  private readonly bridge = inject(TauriBridge);
  /** The `done` of each pane already acknowledged or being acknowledged (its `status_since`). */
  private readonly asked = new Map<string, number>();

  /** Acknowledges every viewed pane that is `done` and not seen yet, once per finished turn. */
  observe(panes: ReadonlyMap<string, Terminal>, viewed: ReadonlySet<string>): void {
    for (const id of [...this.asked.keys()]) if (!panes.has(id)) this.asked.delete(id);
    for (const id of viewed) this.acknowledge(panes.get(id));
  }

  /** Acknowledges one pane the user looks at (the preview of the agent board), once per finished turn. */
  acknowledge(pane: Terminal | undefined): void {
    if (!pane?.hook_agent || pane.agent_status !== "done" || agentSeen(pane)) return;
    const id = pane.terminal_id;
    const since = pane.agent_status_since ?? 0;
    if (this.asked.get(id) === since) return;
    this.asked.set(id, since);
    this.bridge.invoke("pane_mark_seen", { terminalId: id }).catch(() => {
      // The next snapshot asks again; nothing else depends on it.
      if (this.asked.get(id) === since) this.asked.delete(id);
    });
  }
}
