// The snapshot of the demo (#2682): `terminal_create` adds a terminal in a tab of its own.
import type { Snapshot } from "../../app/core/snapshot";
import { SNAPSHOT } from "./data";

export class DemoTerminals {
  private readonly state: Snapshot = structuredClone(SNAPSHOT);
  private created = 0;

  snapshot(): Snapshot {
    return structuredClone(this.state);
  }

  /** The id of the new terminal; null for a space the server does not know. */
  create(spaceId: unknown, cwd: unknown): string | null {
    const space = this.state.spaces.find((s) => s.space_id === spaceId);
    if (!space) return null;
    const n = ++this.created;
    const terminalId = `t-new-${n}`;
    const tabId = `tab-new-${n}`;
    this.state.tabs.push({
      tab_id: tabId,
      space_id: space.space_id,
      label: "shell",
      number: this.state.tabs.filter((t) => t.space_id === space.space_id).length + 1,
      agent_status: "unknown",
      root: { kind: "terminal", terminal_id: terminalId },
      active_terminal: terminalId,
    });
    this.state.terminals.push({
      terminal_id: terminalId,
      tab_id: tabId,
      space_id: space.space_id,
      agent_status: "unknown",
      focused: false,
      survives_restart: true,
      cwd: typeof cwd === "string" ? cwd : space.cwd,
      program: "zsh",
      label: "shell",
    });
    return terminalId;
  }
}
