import { describe, expect, it } from "vitest";
import { flowTab, GITHUB_TAB, spaceTab } from "./editor-tabs";
import {
  focusedScriptSpace,
  missingInputs,
  runBlock,
  runEnd,
  scriptsChangedRoot,
  scriptsListCall,
  type ScriptInput,
  type ScriptRow,
  type ScriptSpace,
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

describe("scriptsListCall (#1097)", () => {
  const of = (more: Partial<ScriptSpace>): ScriptSpace => ({
    spaceId: "s",
    label: "S",
    dir: "/r",
    remote: false,
    machine: null,
    ...more,
  });

  it("lists a local space through scripts_list and a machine's through scripts_remote_list", () => {
    expect(scriptsListCall(of({}))).toEqual({ command: "scripts_list", args: { dir: "/r" } });
    expect(scriptsListCall(null)).toEqual({ command: "scripts_list", args: { dir: null } });
    expect(scriptsListCall(of({ spaceId: "box::s", remote: true, machine: "box" }))).toEqual({
      command: "scripts_remote_list",
      args: { machine: "box", dir: "/r" },
    });
  });

  it("reads the root of a scripts.changed event only", () => {
    expect(scriptsChangedRoot({ kind: "scripts.changed", data: { root: "/r" } })).toBe("/r");
    expect(scriptsChangedRoot({ kind: "terminal.exited", data: { root: "/r" } })).toBeNull();
    expect(scriptsChangedRoot({ kind: "scripts.changed", data: null })).toBeNull();
  });
});

describe("focusedScriptSpace", () => {
  it("takes the space of the first tab that has one: pane, flow or overview", () => {
    expect(focusedScriptSpace([null, GITHUB_TAB, "p2", "p1"], spaces, panes)?.label).toBe("B");
    expect(focusedScriptSpace([flowTab("p1")], spaces, panes)?.label).toBe("A");
    expect(focusedScriptSpace([spaceTab("c")], spaces, panes)).toEqual({
      spaceId: "c",
      label: "C",
      dir: undefined,
      remote: true,
      machine: "box",
    });
    expect(focusedScriptSpace([flowTab("p1")], spaces, panes)?.machine).toBeNull();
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
  droppedTools: [],
  ...more,
});

describe("runBlock", () => {
  const none = { file: null, selection: null };

  it("lets a script that uses neither {file} nor {selection} run anywhere", () => {
    expect(runBlock(script(), none)).toBeNull();
    expect(runBlock(script(), none, true)).toBeNull();
  });

  it("refuses {selection} in a space of a machine, also with a selection (#1097)", () => {
    const withSelection = { file: "/r/a.ts", selection: "x" };
    expect(runBlock(script({ usesSelection: true }), withSelection, true)).toBe(
      "a selection cannot be passed to a remote run yet",
    );
    expect(runBlock(script({ usesSelection: true }), withSelection)).toBeNull();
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

  it("runs no gh-aw workflow that reads the issue or pull request (ADR 0038)", () => {
    const event = script({ ghAw: true, needsEvent: true });
    expect(runBlock(event, { file: "/a.rs", selection: "x" })).toBe(
      "runs only on an issue or pull request",
    );
    expect(runBlock(script({ ghAw: true }), none)).toBeNull();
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
