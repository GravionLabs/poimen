import { describe, expect, it } from "vitest";
import { ownRunFlow, type RunChoice } from "../bottom-panel/run-events";
import { parseStatus } from "../deliver/deliver-status";
import type { Terminal } from "./snapshot";

const NOW = Date.parse("2026-11-07T13:00:00.000Z");
const END = "2026-11-07T12:59:00.000Z";

function run(
  id: string,
  status: "running" | "finished",
  { updated = END, terminal = "t1" } = {},
): RunChoice {
  const parsed = parseStatus({
    v: 1,
    run: id,
    status,
    tasks: [],
    finished: {},
    attentions: [],
    needsYou: false,
    links: [],
    updated,
    tone: "neutral",
    host: { "poimen.terminal": terminal },
    events: [{ type: "run.started", tone: "neutral", ts: updated }],
  });
  if (typeof parsed === "string") throw new Error(parsed);
  return { key: id, root: "/repo", status: parsed };
}

const terminal = (over: Partial<Terminal> = {}): Terminal => ({
  terminal_id: "t1",
  tab_id: "w1:t1",
  space_id: "w1",
  agent_status: "working",
  ...over,
});
const agent = (since: string) =>
  terminal({ hook_agent: "claude", agent_status_since: Date.parse(since) });

const chosen = (pane: Terminal, runs: RunChoice[]) => ownRunFlow(pane, runs, NOW)?.key ?? null;

describe("the choice between a terminal's run and its agent", () => {
  it("draws a running run although an agent is detected, also after its status changed", () => {
    expect(chosen(agent("2026-11-07T12:59:30.000Z"), [run("a", "running")])).toBe("a");
  });

  it("keeps a finished run while the agent's status did not change after its end", () => {
    expect(chosen(agent("2026-11-07T12:58:00.000Z"), [run("a", "finished")])).toBe("a");
    expect(chosen(agent(END), [run("a", "finished")])).toBe("a");
  });

  it("shows the agent once its status changed after the run ended", () => {
    expect(chosen(agent("2026-11-07T12:59:30.000Z"), [run("a", "finished")])).toBeNull();
  });

  it("keeps a finished run in a terminal without an agent", () => {
    const shell = terminal({ agent_status_since: NOW });
    expect(chosen(shell, [run("a", "finished")])).toBe("a");
  });

  it("draws the newest run of the terminal", () => {
    const older = run("a", "finished", { updated: "2026-11-07T12:00:00.000Z" });
    expect(chosen(terminal(), [older, run("b", "finished")])).toBe("b");
  });

  it("leaves an agent without an own run alone", () => {
    const other = run("a", "running", { terminal: "t2" });
    expect(chosen(agent(END), [other])).toBeNull();
    expect(chosen(agent(END), [])).toBeNull();
  });

  it("draws nothing for a terminal with neither", () => {
    expect(chosen(terminal(), [])).toBeNull();
    expect(chosen(terminal(), [run("a", "running", { terminal: "t2" })])).toBeNull();
  });
});
