import { Injector, signal } from "@angular/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { EditorTabs } from "./editor-tabs";
import { Machines } from "./machines";
import { NotificationCenter } from "./notification-center";
import { PreviewSelections } from "./preview-selection";
import { SafeOutputs } from "../safe-outputs-dialog/safe-outputs";
import { ScriptEntries } from "./script-entries";
import { ScriptRuns } from "./script-runs";
import type { ScriptInput, ScriptRow } from "./scripts";
import type { Space, Terminal } from "./snapshot";
import { SpaceActions } from "./space-actions";
import { SpacesStore } from "./spaces-store";
import { TauriBridge } from "./tauri";
import { tauri } from "./tauri.mock";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("./tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./tauri.mock")).tauri.listen,
}));

const row = (more: Partial<ScriptRow> = {}): ScriptRow => ({
  path: "/r/.agents/scripts/review.md",
  fileName: "review.md",
  name: "review",
  description: null,
  harness: "claude",
  triggers: [],
  errors: [],
  hidden: null,
  trust: "trusted",
  inputs: [],
  usesFile: false,
  usesSelection: false,
  needsScheduleConsent: false,
  droppedTools: [],
  ...more,
});
const input = (name: string, more: Partial<ScriptInput> = {}): ScriptInput => ({
  name,
  description: null,
  default: null,
  required: true,
  ...more,
});

const active = signal<string | null>(null);
const groupActives = signal<(string | null)[]>([]);
const notices = { notify: vi.fn(), fail: vi.fn() };
const spaces = signal<Space[]>([]);
const store = {
  refresh: vi.fn(async () => undefined),
  all: () => ({ spaces: spaces() }),
  panes: () =>
    new Map<string, Terminal>([
      ["p1", { terminal_id: "p1", space_id: "s1", cwd: "/r" } as Terminal],
    ]),
};
const space = (id: string, more: Partial<Space> = {}): Space => ({
  space_id: id,
  label: id,
  number: 1,
  agent_status: "unknown",
  cwd: "/r",
  ...more,
});

let runs: ScriptRuns;
let outputs: SafeOutputs;
let machines: Machines;
let notifications: NotificationCenter;
let selections: PreviewSelections;

const started = { status: "started", terminalId: "s1:t2", name: "review" };
const asks = (more = {}) => ({
  status: "ask",
  name: "review",
  path: "/r/.agents/scripts/review.md",
  text: "---\ndescription: d\n---\nPrompt\n",
  hash: "h1",
  changed: false,
  ...more,
});
const calls = () => tauri.calls("scripts_run") as Record<string, unknown>[];

beforeEach(() => {
  tauri.reset();
  notices.notify.mockClear();
  notices.fail.mockClear();
  active.set(null);
  groupActives.set([]);
  spaces.set([space("s1")]);
  const injector = Injector.create({
    providers: [
      TauriBridge,
      PreviewSelections,
      NotificationCenter,
      ScriptRuns,
      SafeOutputs,
      ScriptEntries,
      Machines,
      { provide: SpaceActions, useValue: notices },
      { provide: SpacesStore, useValue: store },
      {
        provide: EditorTabs,
        useValue: {
          activeId: active,
          lastSpaceTab: signal<string | null>("p1"),
          groups: () => groupActives().map((activeId) => ({ activeId })),
        },
      },
    ],
  });
  runs = injector.get(ScriptRuns);
  outputs = injector.get(SafeOutputs);
  machines = injector.get(Machines);
  notifications = injector.get(NotificationCenter);
  selections = injector.get(PreviewSelections);
  tauri.answer("scripts_run", () => started);
});

/** Lets the pending promise chains settle (microtasks only, no timer). */
const flush = async () => {
  for (let i = 0; i < 20; i++) await Promise.resolve();
};

describe("ScriptRuns", () => {
  it("starts a script without inputs at once in the space and directory", async () => {
    runs.start(row(), "project", "s1", "/r");
    await flush();
    expect(calls()).toEqual([
      {
        spaceId: "s1",
        dir: "/r",
        place: "project",
        file: "review.md",
        inputs: {},
        activeFile: null,
        selection: null,
        trustedHash: null,
        schedule: false,
      },
    ]);
    expect(runs.inputs()).toBeNull();
  });

  it("runs a gh-aw workflow listed with the project scripts from its own place", async () => {
    const workflow = row({
      path: "/r/.github/workflows/summary.md",
      fileName: "summary.md",
      name: "summary",
      ghAw: true,
    });
    runs.start(workflow, "project", "s1", "/r");
    await flush();
    expect(calls()).toEqual([expect.objectContaining({ place: "workflows", file: "summary.md" })]);
  });

  it("asks for the inputs first and starts nothing on Cancel", async () => {
    runs.start(row({ inputs: [input("topic")] }), "user", "s1", "/r");
    expect(runs.inputs()?.row.name).toBe("review");
    runs.cancelInputs();
    await flush();
    expect(runs.inputs()).toBeNull();
    expect(calls()).toEqual([]);
  });

  it("starts a field with its default and passes the values on", async () => {
    runs.start(
      row({ inputs: [input("topic"), input("tone", { default: "calm", required: false })] }),
      "user",
      "s1",
      "/r",
    );
    expect(runs.inputs()?.inputs).toEqual({ topic: "", tone: "calm" });
    runs.edit("topic", "rust");
    await runs.submitInputs();
    expect(calls()[0]["inputs"]).toEqual({ topic: "rust", tone: "calm" });
    expect(runs.inputs()).toBeNull();
  });

  it("checks a required input before the start", async () => {
    runs.start(row({ inputs: [input("topic")] }), "user", "s1", "/r");
    await runs.submitInputs();
    expect(runs.inputs()?.missing).toEqual(["topic"]);
    expect(calls()).toEqual([]);
    runs.edit("topic", "x");
    expect(runs.inputs()?.missing).toEqual([]);
    await runs.submitInputs();
    expect(calls()).toHaveLength(1);
  });

  it("gives {file} and {selection} of the active file preview, and only where used", async () => {
    active.set("preview:/r/a.rs");
    selections.set("/r/a.rs", "fn a() {}");
    runs.start(row({ usesFile: true }), "user", "s1", "/r");
    await flush();
    runs.start(row({ usesFile: true, usesSelection: true }), "user", "s1", "/r");
    await flush();
    expect(calls().map((c) => [c["activeFile"], c["selection"]])).toEqual([
      ["/r/a.rs", null],
      ["/r/a.rs", "fn a() {}"],
    ]);
  });

  it("takes {file} and {selection} of a preview beside the Scripts tab while it is the active tab", async () => {
    active.set("poimen:scripts");
    groupActives.set(["poimen:scripts", "preview:/r/b.rs"]);
    selections.set("/r/b.rs", "fn b() {}");
    runs.start(row({ usesFile: true, usesSelection: true }), "user", "s1", "/r");
    await flush();
    expect(calls().map((c) => [c["activeFile"], c["selection"]])).toEqual([
      ["/r/b.rs", "fn b() {}"],
    ]);
  });

  it("still needs an open file when the Scripts tab is active and no group shows a preview", async () => {
    active.set("poimen:scripts");
    groupActives.set(["poimen:scripts", "editor:p1"]);
    runs.start(row({ usesFile: true }), "user", "s1", "/r");
    await flush();
    expect(calls()).toEqual([]);
    expect(notices.notify).toHaveBeenCalledWith("Script: review: needs an open file");
  });

  it("starts nothing and says why while the file or selection is missing", async () => {
    runs.start(row({ usesFile: true }), "user", "s1", "/r");
    runs.start(row({ usesSelection: true }), "user", "s1", "/r");
    await flush();
    expect(calls()).toEqual([]);
    expect(notices.notify.mock.calls.map(([m]) => m)).toEqual([
      "Script: review: needs an open file",
      "Script: review: needs a selection",
    ]);
  });

  it("opens the trust question with the text of the read and runs with its hash on a yes", async () => {
    tauri.answer("scripts_run", (args) => (args?.["trustedHash"] ? started : asks()));
    runs.start(row({ trust: "untrusted" }), "project", "s1", "/r");
    await flush();
    expect(runs.trust()).toMatchObject({ name: "review", hash: "h1", text: asks().text });
    await runs.answerTrust("manual");
    expect(calls().map((c) => c["trustedHash"])).toEqual([null, "h1"]);
    expect(runs.trust()).toBeNull();
  });

  it("starts nothing when the trust question is declined", async () => {
    tauri.answer("scripts_run", () => asks());
    runs.start(row({ trust: "changed" }), "project", "s1", "/r");
    await flush();
    await runs.answerTrust("cancel");
    expect(calls()).toHaveLength(1);
    expect(runs.trust()).toBeNull();
  });

  it("asks again when the file changed after the dialog", async () => {
    tauri.answer("scripts_run", () => asks({ hash: "h2", changed: true }));
    runs.start(row(), "project", "s1", "/r");
    await flush();
    await runs.answerTrust("manual");
    expect(runs.trust()).toMatchObject({ hash: "h2", changed: true });
  });

  it("shows the error of a refused start and starts no pane", async () => {
    tauri.answer("scripts_run", () => {
      throw new Error("agent-scripts not found next to poimen or on PATH");
    });
    runs.start(row(), "user", "s1", "/r");
    await flush();
    expect(notices.fail).toHaveBeenCalledWith(
      "Script: review did not start: agent-scripts not found next to poimen or on PATH",
    );
    expect(store.refresh).not.toHaveBeenCalled();
  });

  it.each([
    [0, "Script review finished", "done"],
    [4, "Script review failed", "error"],
    [5, "Script review timed out", "error"],
    [6, "Script review was refused", "error"],
    [130, "Script review was cancelled", "done"],
    [143, "Script review was cancelled", "done"],
  ])(
    "reports exit code %s in the notification center with a link to the pane",
    async (code, message, status) => {
      runs.start(row(), "user", "s1", "/r");
      await flush();
      tauri.emit("backend", {
        kind: "terminal.exited",
        data: { terminal_id: "s1:t2", exit_code: code },
      });
      const [entry] = notifications.entries();
      expect(entry).toMatchObject({ paneId: "s1:t2", label: "review", message, status });
      expect(notices.notify).not.toHaveBeenCalled();
    },
  );

  it("reports an exit that arrives before the start resolves", async () => {
    let resolve: (v: unknown) => void = () => undefined;
    tauri.answer("scripts_run", () => new Promise((r) => (resolve = r)));
    runs.start(row(), "user", "s1", "/r");
    await flush();
    tauri.emit("backend", {
      kind: "terminal.exited",
      data: { terminal_id: "s1:t2", exit_code: 6 },
    });
    expect(notifications.entries()).toEqual([]);
    resolve(started);
    await flush();
    const [entry] = notifications.entries();
    expect(entry).toMatchObject({ paneId: "s1:t2", message: "Script review was refused" });
  });

  it("ignores the exit of a pane that is not a script run, and each run once", async () => {
    runs.start(row(), "user", "s1", "/r");
    await flush();
    tauri.emit("backend", {
      kind: "terminal.exited",
      data: { terminal_id: "other", exit_code: 1 },
    });
    expect(notifications.entries()).toEqual([]);
    tauri.emit("backend", {
      kind: "terminal.exited",
      data: { terminal_id: "s1:t2", exit_code: 0 },
    });
    tauri.emit("backend", {
      kind: "terminal.exited",
      data: { terminal_id: "s1:t2", exit_code: 0 },
    });
    expect(notifications.entries()).toHaveLength(1);
  });

  describe("safe outputs (#2111)", () => {
    const preview = (items: unknown[]) => ({
      run: "r1",
      workflow: "/r/.github/workflows/triage.md",
      repository: "acme/app",
      number: null,
      notice: "Runs locally",
      unsupported: [],
      items,
    });
    const issue = { id: 1, kind: "create_issue", title: "T", refused: null };

    it("opens the preview of a workflow run with items when it ends, for its directory", async () => {
      tauri.answer("scripts_run", () => ({ ...started, run: "r1" }));
      tauri.answer("scripts_safe_outputs_preview", () => preview([issue]));
      runs.start(row({ ghAw: true }), "project", "s1", "/r");
      await flush();
      expect(outputs.open()).toBeNull();
      tauri.emit("backend", {
        kind: "terminal.exited",
        data: { terminal_id: "s1:t2", exit_code: 0 },
      });
      await flush();
      expect(tauri.calls("scripts_safe_outputs_preview")).toEqual([{ run: "r1" }]);
      expect(outputs.open()).toMatchObject({ dir: "/r", preview: { run: "r1" } });
    });

    it("opens no preview for a run without items or without a run id", async () => {
      tauri.answer("scripts_safe_outputs_preview", () => preview([]));
      runs.start(row(), "user", "s1", "/r");
      await flush();
      tauri.emit("backend", {
        kind: "terminal.exited",
        data: { terminal_id: "s1:t2", exit_code: 0 },
      });
      await flush();
      expect(tauri.calls("scripts_safe_outputs_preview")).toEqual([]);
      tauri.answer("scripts_run", () => ({ ...started, terminalId: "s1:t3", run: "r2" }));
      runs.start(row({ ghAw: true }), "project", "s1", "/r");
      await flush();
      tauri.emit("backend", {
        kind: "terminal.exited",
        data: { terminal_id: "s1:t3", exit_code: 0 },
      });
      await flush();
      expect(tauri.calls("scripts_safe_outputs_preview")).toEqual([{ run: "r2" }]);
      expect(outputs.open()).toBeNull();
    });
  });

  describe("from the palette", () => {
    const entry = { row: row(), place: "project" as const };

    it("starts the script in the focused space and its directory", async () => {
      runs.startFocused(entry);
      await flush();
      expect(calls()).toMatchObject([{ spaceId: "s1", dir: "/r", place: "project" }]);
    });

    it("starts nothing in a space of a machine that is not connected and says why", async () => {
      spaces.set([space("box::s1", { machine: "box" })]);
      const panes = store.panes;
      store.panes = () =>
        new Map([["p1", { terminal_id: "p1", space_id: "box::s1", cwd: "/r" } as Terminal]]);
      try {
        runs.startFocused(entry);
        await flush();
      } finally {
        store.panes = panes;
      }
      expect(calls()).toEqual([]);
      expect(tauri.calls("scripts_remote_run")).toEqual([]);
      expect(notices.notify).toHaveBeenCalledWith(
        "Script: review: box is not a configured machine",
      );
    });
  });

  describe("on a machine (#1097)", () => {
    const remoteCalls = () => tauri.calls("scripts_remote_run") as Record<string, unknown>[];

    beforeEach(async () => {
      tauri.answer("list_machines", () => [
        { name: "box", ssh: "box", reposDir: "~/x", state: "connected", serverVersion: "1" },
      ]);
      await machines.refresh();
      tauri.answer("scripts_remote_run", () => ({
        status: "started",
        terminalId: "box::t7",
        name: "review",
      }));
    });

    it("runs through scripts_remote_run with the qualified space and no selection", async () => {
      runs.start(row({ usesFile: true }), "project", "box::s1", "/srv/app");
      expect(notices.notify).toHaveBeenCalledWith("Script: review: needs an open file");
      runs.start(row(), "project", "box::s1", "/srv/app");
      await flush();
      expect(remoteCalls()).toEqual([
        {
          spaceId: "box::s1",
          dir: "/srv/app",
          file: "review.md",
          place: "project",
          inputs: {},
          activeFile: null,
          trustedHash: null,
          schedule: false,
        },
      ]);
      expect(calls()).toEqual([]);
    });

    it("refuses a script that uses {selection} with the reason", async () => {
      selections.set("/r/a.ts", "picked");
      active.set("preview:/r/a.ts");
      runs.start(row({ usesSelection: true }), "project", "box::s1", "/srv/app");
      await flush();
      expect(remoteCalls()).toEqual([]);
      expect(notices.notify).toHaveBeenCalledWith(
        "Script: review: a selection cannot be passed to a remote run yet",
      );
    });

    it("asks for trust and answers with the hash of the machine's read", async () => {
      tauri.answer("scripts_remote_run", (a) =>
        a?.["trustedHash"] === "h1"
          ? { status: "started", terminalId: "box::t7", name: "review" }
          : asks(),
      );
      runs.start(row(), "project", "box::s1", "/srv/app");
      await flush();
      expect(runs.trust()).toMatchObject({
        hash: "h1",
        run: expect.objectContaining({ spaceId: "box::s1" }),
      });
      await runs.answerTrust("manual");
      expect(remoteCalls().at(-1)).toMatchObject({ trustedHash: "h1" });
    });

    it("passes the schedule consent of the dialog to the machine's run (#1599)", async () => {
      const schedule = { triggers: [], tools: [], dropped: [], refused: null, safeOutputs: false };
      tauri.answer("scripts_remote_run", (a) =>
        a?.["trustedHash"] === "h1"
          ? { status: "started", terminalId: "box::t7", name: "review" }
          : asks({ schedule }),
      );
      runs.start(row(), "project", "box::s1", "/srv/app");
      await flush();
      await runs.answerTrust("schedule");
      expect(remoteCalls().at(-1)).toMatchObject({ trustedHash: "h1", schedule: true });
    });

    it("reviews the schedule of a machine's script there and stores the consent there (#1599)", async () => {
      const schedule = { triggers: [], tools: [], dropped: [], refused: null, safeOutputs: false };
      tauri.answer("scripts_remote_trust_ask", () => ({ ...asks({ schedule }), trusted: true }));
      tauri.answer("scripts_remote_trust", () => ({ status: "trusted" }));
      await runs.askSchedule(row(), "/srv/app", "box::s1");
      expect(tauri.calls("scripts_remote_trust_ask")).toEqual([
        { spaceId: "box::s1", dir: "/srv/app", file: "review.md" },
      ]);
      expect(runs.trust()).toMatchObject({ remoteSpace: "box::s1", run: null });
      await runs.answerTrust("schedule");
      expect(tauri.calls("scripts_remote_trust")).toEqual([
        { spaceId: "box::s1", dir: "/srv/app", file: "review.md", hash: "h1", schedule: true },
      ]);
      expect(tauri.calls("scripts_trust")).toEqual([]);
      expect(remoteCalls()).toEqual([]);
    });

    it("names the machine in the end notification of the run", async () => {
      runs.start(row(), "project", "box::s1", "/srv/app");
      await flush();
      // A local terminal of the same own id is another terminal.
      tauri.emit("backend", { kind: "terminal.exited", data: { terminal_id: "t7", exit_code: 0 } });
      expect(notifications.entries()).toEqual([]);
      tauri.emit("machine:event", {
        machine: "box",
        kind: "terminal.exited",
        data: { terminal_id: "t7", exit_code: 0 },
      });
      const [entry] = notifications.entries();
      expect(entry).toMatchObject({
        paneId: "box::t7",
        label: "review on box",
        message: "Script review on box finished",
      });
    });
  });
});
