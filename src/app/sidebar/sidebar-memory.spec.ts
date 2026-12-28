import { describe, expect, it } from "vitest";
import { buildSpaces, type Snapshot } from "../core/snapshot";
import { DEFAULT_SIDEBAR_ROWS } from "../core/sidebar-rows";
import { cpuText, memoryText, memoryTip, renderRow, rowType, spaceContext } from "./spaces";

const MB = 1024 * 1024;

const pane = (id: string, memory?: number, cpu?: number, kind?: "pss" | "rss") => ({
  terminal_id: id,
  tab_id: `tab-${id}`,
  space_id: "s1",
  agent_status: "idle" as const,
  label: id,
  ...(memory === undefined ? {} : { memory_bytes: memory }),
  ...(kind === undefined ? {} : { memory_kind: kind }),
  ...(cpu === undefined ? {} : { cpu_percent: cpu }),
});

const snapshot = (terminals: object[]): Snapshot =>
  ({
    spaces: [{ space_id: "s1", label: "api", number: 1, agent_status: "idle" }],
    tabs: terminals.map((t, i) => ({
      tab_id: `tab-${(t as { terminal_id: string }).terminal_id}`,
      space_id: "s1",
      label: "x",
      number: i + 1,
      agent_status: "idle",
    })),
    terminals,
  }) as unknown as Snapshot;

const texts = (lines: ReturnType<typeof renderRow>, token = "memory") =>
  lines
    .flat()
    .filter((s) => s.token === token)
    .map((s) => s.text);

describe("memory per terminal and space (#971)", () => {
  it("formats bytes as MB or GB", () => {
    expect(memoryText(undefined)).toBeUndefined();
    expect(memoryText(10)).toBe("1 MB");
    expect(memoryText(340 * MB)).toBe("340 MB");
    expect(memoryText(1536 * MB)).toBe("1.5 GB");
  });

  it("shows the memory of a terminal and the sum on the space", () => {
    const nodes = buildSpaces(
      snapshot([pane("a", 100 * MB), pane("b", 50 * MB), pane("c")]),
      new Map(),
    );
    const [space] = nodes;
    const ctx = spaceContext(space);
    const rows = space.rows.map((r) =>
      texts(renderRow(rowType(r), DEFAULT_SIDEBAR_ROWS[rowType(r)], r, ctx)),
    );
    expect(rows).toEqual([["100 MB"], ["50 MB"], []]);
    expect(texts(renderRow("workspace", DEFAULT_SIDEBAR_ROWS.workspace, space, ctx))).toEqual([
      "150 MB",
    ]);
  });

  it("shows nothing where no terminal reports memory", () => {
    const [space] = buildSpaces(snapshot([pane("a")]), new Map());
    const lines = renderRow(
      "workspace",
      DEFAULT_SIDEBAR_ROWS.workspace,
      space,
      spaceContext(space),
    );
    expect(texts(lines)).toEqual([]);
  });
});

describe("what the memory measures (#1606)", () => {
  const tips = (terminals: object[]) => {
    const [space] = buildSpaces(snapshot(terminals), new Map());
    const ctx = spaceContext(space);
    const tip = (lines: ReturnType<typeof renderRow>) =>
      lines.flat().find((s) => s.token === "memory")?.tip;
    return {
      rows: space.rows.map((r) =>
        tip(renderRow(rowType(r), DEFAULT_SIDEBAR_ROWS[rowType(r)], r, ctx)),
      ),
      space: tip(renderRow("workspace", DEFAULT_SIDEBAR_ROWS.workspace, space, ctx)),
    };
  };

  it("says PSS or RSS on a terminal, and RSS when an older server sends no kind", () => {
    const got = tips([
      pane("a", MB, undefined, "pss"),
      pane("b", MB, undefined, "rss"),
      pane("c", MB),
      pane("d"),
    ]);
    expect(got.rows).toEqual([
      "Memory (PSS): shared pages split among the processes",
      "Memory (RSS): shared pages counted in each process",
      "Memory (RSS): shared pages counted in each process",
      undefined,
    ]);
    expect(got.space).toBe("Memory (PSS and RSS): some terminals report RSS");
  });

  it("says PSS on a space whose terminals all report PSS", () => {
    expect(
      tips([pane("a", MB, undefined, "pss"), pane("b", MB, undefined, "pss"), pane("c")]).space,
    ).toBe("Memory (PSS): shared pages split among the processes");
    expect(memoryTip([])).toBeUndefined();
  });
});

describe("CPU load per terminal and space (#1607)", () => {
  it("formats the percent of one core", () => {
    expect(cpuText(undefined)).toBeUndefined();
    expect(cpuText(0)).toBe("0% CPU");
    expect(cpuText(142)).toBe("142% CPU");
  });

  it("shows the load of a terminal next to its memory and the sum on the space", () => {
    const [space] = buildSpaces(
      snapshot([pane("a", 100 * MB, 12), pane("b", 50 * MB, 3), pane("c", 10 * MB)]),
      new Map(),
    );
    const ctx = spaceContext(space);
    const lines = space.rows.map((r) =>
      renderRow(rowType(r), DEFAULT_SIDEBAR_ROWS[rowType(r)], r, ctx),
    );
    expect(lines.map((l) => texts(l, "cpu"))).toEqual([["12% CPU"], ["3% CPU"], []]);
    const tokens = lines[0].flat().map((s) => s.token);
    expect(tokens.indexOf("cpu")).toBe(tokens.indexOf("memory") + 1);
    const card = renderRow("workspace", DEFAULT_SIDEBAR_ROWS.workspace, space, ctx);
    expect(texts(card, "cpu")).toEqual(["15% CPU"]);
  });

  it("shows nothing where no terminal reports a load", () => {
    const [space] = buildSpaces(snapshot([pane("a", 100 * MB)]), new Map());
    const ctx = spaceContext(space);
    expect(
      texts(renderRow("workspace", DEFAULT_SIDEBAR_ROWS.workspace, space, ctx), "cpu"),
    ).toEqual([]);
  });
});

describe("the terminal behind a value opens its processes (#1611)", () => {
  const segments = (token: string) => {
    const [space] = buildSpaces(
      snapshot([pane("a", 100 * MB, 12), pane("b", 50 * MB), pane("c")]),
      new Map(),
    );
    const ctx = spaceContext(space);
    return {
      rows: space.rows.map((r) =>
        renderRow(rowType(r), DEFAULT_SIDEBAR_ROWS[rowType(r)], r, ctx)
          .flat()
          .filter((s) => s.token === token)
          .map((s) => s.terminalId),
      ),
      space: renderRow("workspace", DEFAULT_SIDEBAR_ROWS.workspace, space, ctx)
        .flat()
        .filter((s) => s.token === token)
        .map((s) => s.terminalId),
    };
  };

  it("names the terminal on its memory and CPU values, not on the sums of a space", () => {
    expect(segments("memory")).toEqual({ rows: [["a"], ["b"], []], space: [undefined] });
    expect(segments("cpu")).toEqual({ rows: [["a"], [], []], space: [undefined] });
  });
});
