import { Injector } from "@angular/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { AgentSeen } from "./agent-seen";
import type { Terminal } from "./snapshot";
import { TauriBridge } from "./tauri";

const pane = (id: string, over: Partial<Terminal> = {}): Terminal =>
  ({
    terminal_id: id,
    tab_id: "tab",
    space_id: "s",
    hook_agent: "claude",
    agent_status: "done",
    agent_status_since: 1000,
    ...over,
  }) as Terminal;

const map = (...panes: Terminal[]) => new Map(panes.map((p) => [p.terminal_id, p]));

describe("AgentSeen", () => {
  let invoke: ReturnType<typeof vi.fn>;
  let seen: AgentSeen;

  beforeEach(() => {
    invoke = vi.fn(() => Promise.resolve());
    seen = Injector.create({
      providers: [
        { provide: TauriBridge, useValue: { invoke } },
        { provide: AgentSeen, useClass: AgentSeen, deps: [] },
      ],
    }).get(AgentSeen);
  });

  it("acknowledges a viewed done agent once per finished turn", () => {
    seen.observe(map(pane("t1")), new Set(["t1"]));
    seen.observe(map(pane("t1")), new Set(["t1"]));
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenCalledWith("pane_mark_seen", { terminalId: "t1" });
    seen.observe(map(pane("t1", { agent_status_since: 2000 })), new Set(["t1"]));
    expect(invoke).toHaveBeenCalledTimes(2);
  });

  it("leaves an agent that is not viewed, already seen, not done or no agent alone", () => {
    seen.observe(map(pane("t1")), new Set());
    seen.observe(map(pane("t2", { agent_seen_at: 1500 })), new Set(["t2"]));
    seen.observe(map(pane("t3", { agent_status: "working" })), new Set(["t3"]));
    seen.observe(map(pane("t4", { hook_agent: undefined })), new Set(["t4"]));
    expect(invoke).not.toHaveBeenCalled();
  });

  it("asks again at the next snapshot when the call failed", async () => {
    invoke.mockRejectedValueOnce(new Error("offline"));
    seen.observe(map(pane("t1")), new Set(["t1"]));
    await Promise.resolve();
    await Promise.resolve();
    seen.observe(map(pane("t1")), new Set(["t1"]));
    expect(invoke).toHaveBeenCalledTimes(2);
  });
});
