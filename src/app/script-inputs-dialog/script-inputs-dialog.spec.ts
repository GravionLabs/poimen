// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { ScriptRuns } from "../core/script-runs";
import type { ScriptRow } from "../core/scripts";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { expectFocusInside, focusOpener, press } from "../ui/dialog-shell/dialog-contract";
import { ScriptInputsDialog } from "./script-inputs-dialog";

const bridge = { invoke: vi.fn(), listen: vi.fn(async () => () => undefined) };
const store = { refresh: vi.fn(async () => undefined), snapshot: () => ({}) };

const script: ScriptRow = {
  path: "/u/scripts/write.md",
  fileName: "write.md",
  name: "write",
  description: "Writes a text",
  harness: "claude",
  triggers: [],
  errors: [],
  hidden: null,
  trust: null,
  inputs: [
    { name: "topic", description: "What to write about", default: null, required: true },
    { name: "tone", description: null, default: "calm", required: false },
  ],
  usesFile: false,
  usesSelection: false,
  needsScheduleConsent: false,
  droppedTools: [],
};

async function setup() {
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: TauriBridge, useValue: bridge },
      { provide: SpacesStore, useValue: store },
    ],
  });
  TestBed.overrideComponent(ScriptInputsDialog, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/script-inputs-dialog/script-inputs-dialog.html", "utf8"),
    },
  });
  bridge.invoke.mockImplementation(async (command: string) =>
    command === "scripts_run"
      ? { status: "started", terminalId: "s1:t2", name: "write" }
      : undefined,
  );
  const runs = TestBed.inject(ScriptRuns);
  const fixture = TestBed.createComponent(ScriptInputsDialog);
  const root = fixture.nativeElement as HTMLElement;
  const settle = async () => {
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
  };
  runs.start(script, "user", "s1", "/r");
  await settle();
  const field = (name: string) =>
    root.querySelector<HTMLInputElement>(`[data-testid=input-${name}]`)!;
  const type = async (name: string, value: string) => {
    const input = field(name);
    input.value = value;
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await settle();
  };
  const click = async (selector: string) => {
    root.querySelector<HTMLButtonElement>(selector)!.click();
    await settle();
  };
  const runCalls = () => bridge.invoke.mock.calls.filter(([c]) => c === "scripts_run");
  return { runs, root, field, type, click, runCalls, settle };
}

describe("ScriptInputsDialog", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  beforeEach(() => bridge.invoke.mockReset());

  it("has one field per input with its description and default, and starts nothing yet", async () => {
    const { root, field, runCalls } = await setup();
    expect(root.querySelector("h2, [role=heading], header")?.textContent).toContain("write");
    expect(root.textContent).toContain("What to write about");
    expect(field("topic").value).toBe("");
    expect(field("tone").value).toBe("calm");
    expect(runCalls()).toHaveLength(0);
  });

  it("refuses an empty required input, names it and starts nothing", async () => {
    const { root, click, runCalls } = await setup();
    await click(".confirm");
    expect(runCalls()).toHaveLength(0);
    expect(root.textContent).toContain("topic is required");
    expect(root.querySelector("dialog")).not.toBeNull();
  });

  it("runs with what was typed and the default of an untouched field", async () => {
    const { root, type, click, runCalls } = await setup();
    await type("topic", "rust");
    await click(".confirm");
    expect(runCalls()).toHaveLength(1);
    expect(runCalls()[0][1]).toMatchObject({ inputs: { topic: "rust", tone: "calm" } });
    expect(root.querySelector("dialog")).toBeNull();
  });

  it("passes a field the user emptied as empty, so the runner falls back to its default", async () => {
    const { type, click, runCalls } = await setup();
    await type("topic", "x");
    await type("tone", "");
    await click(".confirm");
    expect(runCalls()[0][1]).toMatchObject({ inputs: { topic: "x", tone: "" } });
  });

  it("Cancel starts nothing and closes the dialog", async () => {
    const { root, click, runCalls } = await setup();
    await click(".cancel");
    expect(runCalls()).toHaveLength(0);
    expect(root.querySelector("dialog")).toBeNull();
  });

  it("has the focus in the first field, Escape cancels and the focus goes back", async () => {
    const opener = focusOpener();
    const { root, field, runs, runCalls, settle } = await setup();
    expectFocusInside(root);
    expect(document.activeElement).toBe(field("topic"));
    press("Escape");
    await vi.waitFor(() => expect(runs.inputs()).toBeNull());
    await settle();
    expect(runCalls()).toHaveLength(0);
    expect(document.activeElement).toBe(opener);
  });

  it("Run is the one primary button, on the right", async () => {
    const { root } = await setup();
    const buttons = [...root.querySelectorAll<HTMLButtonElement>(".dialog-buttons button")];
    expect(buttons.map((b) => b.textContent?.trim())).toEqual(["Cancel", "Run"]);
    expect(buttons[1].getAttribute("variant")).toBeNull();
  });
});
