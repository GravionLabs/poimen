// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { Attention } from "../core/attention";
import { PaneActions } from "../core/pane-actions";
import type { Terminal } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { StartGate } from "../core/start-gate";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE } from "../core/ui-state";
import type { ChangeList, ChangedFile } from "./changes";
import type { ConflictResolve } from "./conflict-resolve";
import { ChangesView } from "./changes-view";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

beforeAll(() => {
  // jsdom has no layout; CodeMirror measures text through ranges.
  const empty = { length: 0, item: () => null, [Symbol.iterator]: [][Symbol.iterator] };
  Range.prototype.getClientRects = () => empty as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => new DOMRect();
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

const file = (path: string, conflicted: boolean): ChangedFile =>
  ({
    path,
    old_path: null,
    status: "modified",
    additions: 1,
    deletions: 1,
    binary: false,
    staged: false,
    conflicted,
  }) as ChangedFile;

const LIST: ChangeList = {
  base: "origin/main",
  scope: "uncommitted",
  from: "abc",
  files: [file("a.ts", true), file("b.ts", true), file("c.ts", false)],
  operation: { kind: "merge", step: null, total: null, conflicts: true },
};

const MARKED = "<<<<<<< HEAD\nx\n=======\ny\n>>>>>>> feature/x\n";
const panes = signal(new Map<string, Terminal>());
const openTerminalIn = vi.fn();

function agent(id: string): Terminal {
  return {
    terminal_id: id,
    tab_id: "t",
    space_id: "s",
    cwd: "/repo",
    agent_status: "idle",
    agent: "claude",
  } as unknown as Terminal;
}

async function render() {
  tauri.answer("changes_list", () => LIST);
  tauri.answer("changes_file", () => ({
    state: "text",
    old: "o",
    new: MARKED,
  }));
  TestBed.configureTestingModule({
    providers: [
      {
        provide: UI_STORAGE,
        useValue: { getItem: () => null, setItem: () => undefined },
      },
      { provide: SpacesStore, useValue: { panes } },
      { provide: Attention, useValue: new Attention() },
      { provide: PaneActions, useValue: { openTerminalIn } },
    ],
  });
  const fixture = TestBed.createComponent(ChangesView);
  fixture.componentRef.setInput("dir", "/repo");
  fixture.detectChanges();
  for (let i = 0; i < 3; i++) {
    await new Promise<void>((r) => setImmediate(r));
    fixture.detectChanges();
    await fixture.whenStable();
  }
  const uncommitted = [...fixture.nativeElement.querySelectorAll("button")].find(
    (b) => (b as HTMLElement).textContent?.trim() === "Uncommitted",
  ) as HTMLElement;
  uncommitted.click();
  for (let i = 0; i < 3; i++) {
    await new Promise<void>((r) => setImmediate(r));
    fixture.detectChanges();
    await fixture.whenStable();
  }
  return fixture;
}

const q = (f: { nativeElement: HTMLElement }, sel: string) =>
  f.nativeElement.querySelector(sel) as HTMLElement | null;
const settle = () => new Promise<void>((r) => setImmediate(r));

afterEach(() => TestBed.resetTestingModule());

beforeEach(() => {
  tauri.reset();
  panes.set(new Map());
  openTerminalIn.mockReset();
});

describe("Resolve with agent", () => {
  it("has an entry on conflicted rows and on the Conflicts header only", async () => {
    const f = await render();
    expect(q(f, '[data-section="conflicts"] .resolve-all')).not.toBeNull();
    expect(q(f, '[data-section="changes"] .resolve-all')).toBeNull();
    expect(f.nativeElement.querySelectorAll(".file .resolve").length).toBe(2);
    expect(q(f, '[data-path="c.ts"] .resolve')).toBeNull();
  });

  it("prompts the agent of the directory with the file, the operation and the sides", async () => {
    panes.set(new Map([["p1", agent("p1")]]));
    tauri.answer("agent_prompt", () => ({
      kind: "started",
      status: "working",
    }));
    const f = await render();
    q(f, '[data-path="a.ts"] .resolve')!.click();
    await settle();
    await settle();
    const [call] = tauri.calls("agent_prompt") as {
      target: string;
      text: string;
    }[];
    expect(call?.target).toBe("p1");
    expect(call?.text).toContain("a merge in progress");
    expect(call?.text).toContain("- ` a.ts `");
    expect(call?.text).not.toContain("b.ts");
    expect(call?.text).toContain("feature/x");
    expect(tauri.calls("agent_start")).toEqual([]);
  });

  it("the header entry sends all conflicted files", async () => {
    panes.set(new Map([["p1", agent("p1")]]));
    tauri.answer("agent_prompt", () => ({
      kind: "started",
      status: "working",
    }));
    const f = await render();
    q(f, ".resolve-all")!.click();
    await settle();
    await settle();
    const [call] = tauri.calls("agent_prompt") as { text: string }[];
    expect(call?.text).toContain("Conflicted files:");
    expect(call?.text).toContain("a.ts");
    expect(call?.text).toContain("b.ts");
    expect(call?.text).not.toContain("c.ts");
  });

  it("starts an agent with the first available harness when none runs in the directory", async () => {
    openTerminalIn.mockResolvedValue({ terminal_id: "new" });
    tauri.answer("get_harnesses", () => [
      { id: "gone", command: ["gone"], available: false },
      { id: "claude", command: ["claude"], available: true },
    ]);
    tauri.answer("agent_start", () => null);
    tauri.answer("agent_prompt", () => ({
      kind: "started",
      status: "working",
    }));
    const f = await render();
    q(f, ".resolve-all")!.click();
    await settle();
    await settle();
    await settle();
    expect(openTerminalIn).toHaveBeenCalledWith("/repo");
    const [start] = tauri.calls("agent_start") as {
      terminalId: string;
      kind: string;
    }[];
    expect(start).toMatchObject({ terminalId: "new", kind: "claude" });
    const [prompt] = tauri.calls("agent_prompt") as { target: string }[];
    expect(prompt?.target).toBe("new");
  });

  it("asks the start gate before the terminal; a cancel starts nothing (#1804)", async () => {
    tauri.answer("get_harnesses", () => [{ id: "claude", command: ["claude"], available: true }]);
    tauri.answer("limits_start_gate", () => "Claude 5h at 86 %, resets 09:50");
    const f = await render();
    const gate = TestBed.inject(StartGate);
    q(f, ".resolve-all")!.click();
    await vi.waitFor(() => expect(gate.current()).not.toBeNull());
    gate.current()!.answer(false);
    await settle();
    expect(openTerminalIn).not.toHaveBeenCalled();
    expect(tauri.calls("agent_start")).toEqual([]);
    expect(tauri.calls("agent_prompt")).toEqual([]);
  });

  it("says why when no harness is available and sends nothing", async () => {
    tauri.answer("get_harnesses", () => []);
    const f = await render();
    q(f, ".resolve-all")!.click();
    await settle();
    await settle();
    f.detectChanges();
    expect(openTerminalIn).not.toHaveBeenCalled();
    expect(tauri.calls("agent_prompt")).toEqual([]);
    expect(f.nativeElement.textContent).toContain("No agent harness is available.");
  });

  it("is off with a reason while several agents run and none is picked", async () => {
    panes.set(
      new Map([
        ["p1", agent("p1")],
        ["p2", agent("p2")],
      ]),
    );
    const f = await render();
    const entry = q(f, ".resolve-all") as HTMLButtonElement;
    expect(entry.disabled).toBe(true);
    expect(
      (f.componentInstance as unknown as { resolver: ConflictResolve }).resolver.blocked(),
    ).toContain("Pick the agent");
  });
});
