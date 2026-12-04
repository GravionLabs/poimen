import { describe, expect, it } from "vitest";
import { flowTab, GITHUB_TAB, spaceTab } from "./editor-tabs";
import {
  focusedScriptSpace,
  missingInputs,
  runBlock,
  runEnd,
  type ScriptInput,
  type ScriptRow,
} from "./scripts";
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
      spaceId: "c",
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

const script = (more: Partial<ScriptRow> = {}): ScriptRow => ({
  path: "/s/a.md",
  fileName: "a.md",
  name: "a",
  description: null,
  harness: "claude",
  triggers: [],
  errors: [],
  hidden: null,
  trust: null,
  inputs: [],
  usesFile: false,
  usesSelection: false,
  needsScheduleConsent: false,
  ...more,
});

describe("runBlock", () => {
  const none = { file: null, selection: null };

  it("lets a script that uses neither {file} nor {selection} run anywhere", () => {
    expect(runBlock(script(), none)).toBeNull();
  });

  it("names what a script needs and the preview lacks", () => {
    expect(runBlock(script({ usesFile: true }), none)).toBe("needs an open file");
    expect(runBlock(script({ usesSelection: true }), { file: "/a.rs", selection: null })).toBe(
      "needs a selection",
    );
    expect(
      runBlock(script({ usesFile: true, usesSelection: true }), { file: "/a.rs", selection: "x" }),
    ).toBeNull();
  });

  it("never runs an invalid script", () => {
    expect(runBlock(script({ errors: ["body: empty"] }), none)).toBe("the script is invalid");
  });
});

describe("runEnd", () => {
  it.each([
    [0, true, "finished"],
    [2, false, "was refused: invalid script or arguments"],
    [3, false, "failed: the agent could not be started"],
    [4, false, "failed"],
    [5, false, "timed out"],
    [6, false, "was refused"],
    [130, true, "was cancelled"],
    [143, true, "was cancelled"],
    [null, true, "ended by a signal"],
    [1, false, "ended with exit code 1"],
  ])("exit code %s", (code, ok, text) => {
    expect(runEnd(code)).toEqual({ ok, text });
  });
});

describe("missingInputs", () => {
  const input = (name: string, more: Partial<ScriptInput> = {}): ScriptInput => ({
    name,
    description: null,
    default: null,
    required: true,
    ...more,
  });

  it("asks for a required input without a default that is empty or blank", () => {
    const inputs = [
      input("a"),
      input("b"),
      input("c", { default: "x" }),
      input("d", { required: false }),
    ];
    expect(missingInputs(inputs, { a: "  ", b: "v", c: "", d: "" })).toEqual(["a"]);
    expect(missingInputs(inputs, { a: "1", b: "2" })).toEqual([]);
  });
});
