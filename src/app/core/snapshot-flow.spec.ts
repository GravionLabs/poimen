import { describe, expect, it } from "vitest";

import { flowAgentName, flowSession, supportsFlow, type Terminal } from "./snapshot";

const pane = (over: Partial<Terminal>): Terminal => ({
  terminal_id: "w1:p1",
  tab_id: "w1:t1",
  space_id: "w1",
  agent_status: "unknown",
  ...over,
});

describe("flow agents", () => {
  const session = { value: "0b7e-c0" };

  it("follows Claude Code and Copilot CLI panes", () => {
    for (const agent of ["claude", "copilot", " copilot "]) {
      expect(supportsFlow(pane({ agent })), agent).toBe(true);
      expect(flowSession(pane({ agent, agent_session: session })), agent).toBe("0b7e-c0");
    }
    expect(supportsFlow(pane({ agent: "gemini" }))).toBe(false);
    expect(flowAgentName(pane({ agent: "claude" }))).toBe("Claude Code");
    expect(flowAgentName(pane({ agent: "copilot" }))).toBe("GitHub Copilot CLI");
    expect(flowAgentName(pane({ agent: "codex" }))).toBe("Codex CLI");
    expect(flowSession(pane({ agent: "codex", agent_session: session }))).toBe(session.value);
  });

  it("does not follow other agents, plain terminals or panes without a session", () => {
    for (const agent of ["opencode", "gemini", "toString", "", undefined]) {
      expect(supportsFlow(pane({ agent })), agent).toBe(false);
      expect(flowSession(pane({ agent, agent_session: session })), agent).toBeNull();
      expect(flowAgentName(pane({ agent })), agent).toBeUndefined();
    }
    expect(supportsFlow(undefined)).toBe(false);
    expect(flowSession(pane({ agent: "copilot" }))).toBeNull();
    expect(flowSession(pane({ agent: "copilot", agent_session: { value: "" } }))).toBeNull();
  });

  it("follows the hook agent behind a program's own status (#1896)", () => {
    const osc = pane({
      agent: "claude-code",
      hook_agent: "claude",
      agent_session: session,
    });
    expect(flowAgentName(osc)).toBe("Claude Code");
    expect(flowSession(osc)).toBe("0b7e-c0");
    expect(supportsFlow(pane({ agent: "deliver" }))).toBe(false);
  });
});
