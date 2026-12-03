// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { ScriptRuns } from "../core/script-runs";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { expectFocusInside, focusOpener, press } from "../ui/dialog-shell/dialog-contract";
import { TrustDialog } from "./trust-dialog";

const bridge = { invoke: vi.fn(), listen: vi.fn(async () => () => undefined) };
const store = { refresh: vi.fn(async () => undefined), snapshot: () => ({}) };

const TEXT = "---\ndescription: Reviews\n---\nReview the diff of {dir}.\n";
const ask = (more = {}) => ({
  status: "ask",
  name: "review",
  path: "/work/app/.agents/scripts/review.md",
  text: TEXT,
  hash: "h1",
  changed: false,
  ...more,
});
const row = {
  path: "/work/app/.agents/scripts/review.md",
  fileName: "review.md",
  name: "review",
  description: null,
  harness: "claude",
  triggers: [],
  errors: [],
  hidden: null,
  trust: "untrusted",
  inputs: [],
  usesFile: false,
  usesSelection: false,
} as const;

async function setup(answer: (args: Record<string, unknown>) => unknown) {
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: TauriBridge, useValue: bridge },
      { provide: SpacesStore, useValue: store },
    ],
  });
  TestBed.overrideComponent(TrustDialog, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/trust-dialog/trust-dialog.html", "utf8"),
    },
  });
  bridge.invoke.mockImplementation(async (command: string, args: Record<string, unknown>) =>
    command === "scripts_run" ? answer(args) : undefined,
  );
  const runs = TestBed.inject(ScriptRuns);
  const fixture = TestBed.createComponent(TrustDialog);
  const root = fixture.nativeElement as HTMLElement;
  const settle = async () => {
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
  };
  runs.start(row, "project", "s1", "/work/app");
  await vi.waitFor(() => expect(runs.trust()).not.toBeNull());
  await settle();
  const click = async (selector: string) => {
    root.querySelector<HTMLButtonElement>(selector)!.click();
    await settle();
  };
  const runCalls = () => bridge.invoke.mock.calls.filter(([c]) => c === "scripts_run");
  return { runs, root, click, runCalls, settle };
}

describe("TrustDialog for a script (#1094)", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  beforeEach(() => bridge.invoke.mockReset());

  it("shows the frontmatter and the prompt of the read and runs nothing before the answer", async () => {
    const { root, runCalls } = await setup(() => ask());
    expect(root.querySelector("[data-testid=script-text]")?.textContent).toBe(TEXT);
    expect(root.textContent).toContain("/work/app/.agents/scripts/review.md");
    expect(root.querySelector("[data-testid=script-hint]")?.textContent).toContain(
      "not been trusted",
    );
    expect(runCalls()).toHaveLength(1);
  });

  it("says that a script changed since it was trusted", async () => {
    const { root } = await setup(() => ask({ changed: true }));
    expect(root.querySelector("[data-testid=script-hint]")?.textContent).toContain("changed");
  });

  it("Trust and run runs it with the hash it showed", async () => {
    const { root, click, runCalls } = await setup((args) =>
      args["trustedHash"] ? { status: "started", terminalId: "s1:t2", name: "review" } : ask(),
    );
    await click(".confirm");
    expect(runCalls().map(([, args]) => args.trustedHash)).toEqual([null, "h1"]);
    expect(root.querySelector("dialog")).toBeNull();
  });

  it("Cancel starts nothing and closes the dialog", async () => {
    const { root, click, runCalls } = await setup(() => ask());
    await click(".cancel");
    expect(runCalls()).toHaveLength(1);
    expect(root.querySelector("dialog")).toBeNull();
  });

  it("asks again when the file changed after the dialog", async () => {
    const { root, click, runCalls } = await setup(() => ask());
    bridge.invoke.mockImplementation(async () => ask({ hash: "h2", changed: true }));
    await click(".confirm");
    expect(runCalls()).toHaveLength(2);
    expect(root.querySelector("dialog")).not.toBeNull();
    expect(root.querySelector("[data-testid=script-hint]")?.textContent).toContain("changed");
  });

  it("Cancel has the focus, Enter does not trust, Escape cancels and the focus goes back", async () => {
    const opener = focusOpener();
    const { root, runCalls, runs, settle } = await setup(() => ask());
    expectFocusInside(root);
    expect(document.activeElement?.textContent).toContain("Cancel");
    press("Enter");
    expect(runCalls()).toHaveLength(1);
    press("Escape");
    await vi.waitFor(() => expect(runs.trust()).toBeNull());
    await settle();
    expect(document.activeElement).toBe(opener);
  });
});
