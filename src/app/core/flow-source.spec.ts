import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { parseStatus, type DeliverCard } from "../deliver/deliver-status";
import { ownRunFlow, pickRunOf, runsOfSpace, selectRun } from "../bottom-panel/run-events";
import { resolveFlowPane } from "./flow-follow";
import { flowSession, supportsFlow, type Terminal } from "./snapshot";

// Which source the Flow tab and the Events tab show, one row per case (#486, #537, #801, #1694,
// #1896, #2068). Each row drives the public function that owns its choice over the snapshot
// fixture; the expected source is a literal: a terminal id, a run id, a session id or `null`.

interface RawRun {
  run: string;
  root: string;
  host: Record<string, string>;
  started: string;
  updated: string;
  status: string;
  outcome?: string;
}
interface Fixture {
  terminals: Terminal[];
  runs: RawRun[];
}

const fixture = (): Fixture =>
  JSON.parse(readFileSync("src/app/core/fixtures/flow-source-snapshot.json", "utf8"));

const NOW = Date.parse("2026-11-07T13:00:00.000Z");

const { terminals, runs: rawRuns } = fixture();
const pane = (id: string, over: Partial<Terminal> = {}): Terminal => {
  const found = terminals.find((t) => t.terminal_id === id);
  if (!found) throw new Error(`no terminal ${id} in the fixture`);
  return { ...found, ...over };
};

const cards: DeliverCard[] = rawRuns.map((r) => {
  const status = parseStatus({
    v: 1,
    run: r.run,
    status: r.status,
    outcome: r.outcome ?? null,
    tasks: [],
    finished: {},
    attentions: [],
    needsYou: false,
    links: [],
    updated: r.updated,
    tone: "neutral",
    host: r.host,
    events: [{ type: "run.started", tone: "neutral", ts: r.started }],
  });
  if (typeof status === "string") throw new Error(status);
  return { root: r.root, run: r.run, state: { kind: "ok", status } };
});

/** The agents of a space, in fixture order: what the Flow tab can follow. */
const agentsOf = (space: string): Terminal[] =>
  terminals.filter((t) => t.space_id === space && supportsFlow(t));

/** The runs of the repository `/repo`, newest first, as the Events tab lists them. */
const repoRuns = () => runsOfSpace(cards, "/repo");

interface Row {
  name: string;
  source: () => string | null;
  expect: string | null;
}

const rows: Row[] = [
  // The Flow tab's agent pane (resolveFlowPane).
  {
    name: "an active agent tab is followed, although another agent was active last",
    source: () => resolveFlowPane(pane("agent-a"), agentsOf("s1"), "agent-b")?.terminal_id ?? null,
    expect: "agent-a",
  },
  {
    name: "a shell tab follows the agent that was active last when the space has two",
    source: () => resolveFlowPane(pane("shell"), agentsOf("s1"), "agent-b")?.terminal_id ?? null,
    expect: "agent-b",
  },
  {
    name: "a shell tab follows the only agent of the space",
    source: () => resolveFlowPane(pane("shell"), agentsOf("s2"), undefined)?.terminal_id ?? null,
    expect: "plain-agent",
  },
  {
    name: "a shell tab in a space without agents follows none",
    source: () => resolveFlowPane(pane("shell"), [], undefined)?.terminal_id ?? null,
    expect: null,
  },
  {
    name: "a script tab that runs an agent is followed as an agent pane",
    source: () => resolveFlowPane(pane("script"), agentsOf("s1"), "agent-b")?.terminal_id ?? null,
    expect: "script",
  },
  {
    name: "a picked pane wins over the active agent",
    source: () =>
      resolveFlowPane(pane("agent-a"), agentsOf("s1"), "agent-a", "agent-b")?.terminal_id ?? null,
    expect: "agent-b",
  },
  // The script run of a terminal (ownRunFlow), which wins over the agent in that terminal.
  {
    name: "a script run whose pane runs Claude: Flow keeps the run graph",
    source: () => ownRunFlow(pane("script"), repoRuns(), NOW)?.status.run ?? null,
    expect: "run-live",
  },
  {
    name: "a running run is not replaced by the agent's later status change (#537)",
    source: () =>
      ownRunFlow(pane("script", { agent_status_since: NOW }), repoRuns(), NOW)?.status.run ?? null,
    expect: "run-live",
  },
  {
    name: "a pane without a run of its own leaves the agent flow",
    source: () => ownRunFlow(pane("plain-agent"), repoRuns(), NOW)?.status.run ?? null,
    expect: null,
  },
  // Events: the run it shows for the repository (selectRun).
  {
    name: "two runs in one repository, one finished: the newest running one by default",
    source: () => selectRun(repoRuns(), null, null, NOW)?.status.run ?? null,
    expect: "run-live",
  },
  {
    name: "two runs in one repository: Events keeps the picked finished run",
    source: () => {
      const runs = repoRuns();
      const done = runs.find((r) => r.status.run === "run-done");
      return selectRun(runs, null, pickRunOf(runs, done?.key ?? ""), NOW)?.status.run ?? null;
    },
    expect: "run-done",
  },
  // The agent's session the transcripts follow (flowSession).
  {
    name: "a new session id in the same pane after /clear: the new session",
    source: () =>
      flowSession({ ...pane("agent-a"), agent_session: { value: "sess-a-after-clear" } }),
    expect: "sess-a-after-clear",
  },
  {
    name: "a pane without a session reported yet follows none",
    source: () => flowSession(pane("agent-a", { agent_session: undefined })),
    expect: null,
  },
];

describe("flow source", () => {
  it.each(rows)("$name", ({ source, expect: expected }) => {
    expect(source()).toBe(expected);
  });
});

describe("agents the Flow tab can follow", () => {
  it("reports an agent reported by hook as supported", () => {
    expect(supportsFlow(pane("agent-a"))).toBe(true);
  });
  it("reports an agent reported through OSC 7501 as supported", () => {
    expect(supportsFlow(pane("agent-b"))).toBe(true);
  });
  it("reports a shell as not supported", () => {
    expect(supportsFlow(pane("shell"))).toBe(false);
  });
});
