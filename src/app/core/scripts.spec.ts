import { describe, expect, it } from "vitest";
import { flowTab, GITHUB_TAB, spaceTab } from "./editor-tabs";
import { focusedScriptSpace } from "./scripts";
import type { Space, Terminal } from "./snapshot";

const space = (id: string, more: Partial<Space> = {}): Space => ({
  space_id: id,
  label: id.toUpperCase(),
  number: 1,
  agent_status: "unknown",
  ...more,
});
const pane = (id: string, spaceId: string, cwd: string) =>
  ({ terminal_id: id, space_id: spaceId, cwd }) as Terminal;
const panes = new Map([
  ["p1", pane("p1", "a", "/a/sub")],
  ["p2", pane("p2", "b", "/b/pane")],
]);
const spaces = [space("a"), space("b", { cwd: "/b" }), space("c", { machine: "box" })];

describe("focusedScriptSpace", () => {
  it("takes the space of the first tab that has one: pane, flow or overview", () => {
    expect(focusedScriptSpace([null, GITHUB_TAB, "p2", "p1"], spaces, panes)?.label).toBe("B");
    expect(focusedScriptSpace([flowTab("p1")], spaces, panes)?.label).toBe("A");
    expect(focusedScriptSpace([spaceTab("c")], spaces, panes)).toEqual({
      label: "C",
      dir: undefined,
      remote: true,
    });
  });

  it("takes the directory of the space, else that of its terminal", () => {
    expect(focusedScriptSpace(["p2"], spaces, panes)?.dir).toBe("/b");
    expect(focusedScriptSpace([spaceTab("a")], spaces, panes)?.dir).toBe("/a/sub");
  });

  it("finds none without a tab of a space that is still there", () => {
    expect(
      focusedScriptSpace([null, GITHUB_TAB, "gone", spaceTab("gone")], spaces, panes),
    ).toBeNull();
  });
});
