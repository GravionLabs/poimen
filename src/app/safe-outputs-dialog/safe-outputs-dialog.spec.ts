// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { SpaceActions } from "../core/space-actions";
import { TauriBridge } from "../core/tauri";
import { expectFocusInside, focusOpener, press } from "../ui/dialog-shell/dialog-contract";
import { SafeOutputs, type SafeOutputPreview } from "./safe-outputs";
import { SafeOutputsDialog } from "./safe-outputs-dialog";

const bridge = {
  invoke: vi.fn(),
  listen: vi.fn(async () => () => undefined),
  openUrl: vi.fn(async () => undefined),
};
const spaces = { notify: vi.fn(), fail: vi.fn() };

const NOTICE =
  "Runs locally: no network firewall and no threat detection of GitHub Agentic Workflows";

const PREVIEW: SafeOutputPreview = {
  run: "r1",
  workflow: "/r/.github/workflows/triage.md",
  repository: "acme/app",
  number: 4,
  notice: NOTICE,
  unsupported: ["update-issue"],
  items: [
    {
      id: 1,
      kind: "create_issue",
      repository: "acme/app",
      title: "[ai] Flaky test",
      body: "It fails on CI",
      labels: ["auto"],
      refused: null,
    },
    {
      id: 2,
      kind: "add_comment",
      repository: "acme/app",
      number: 4,
      body: "Looks good",
      refused: null,
    },
    {
      id: 3,
      kind: "create_pull_request",
      repository: "acme/app",
      title: "Change CI",
      diff: "diff --git a/.github/workflows/ci.yml b/.github/workflows/ci.yml\n",
      refused: "refused: the changes touch .github/workflows/",
    },
  ],
};

/** The approve button of an item: "Approve and apply", or "Try again" after a failure. */
const APPROVE = /^(Approve and apply|Try again)$/;
const DROP = /^Drop$/;

/** The buttons below `el` whose visible name matches `name`. */
function buttons(el: Element, name: RegExp): HTMLButtonElement[] {
  return [...el.querySelectorAll("button")].filter((b) => name.test(b.textContent?.trim() ?? ""));
}

async function setup(apply: (args: Record<string, unknown>) => unknown) {
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: TauriBridge, useValue: bridge },
      { provide: SpaceActions, useValue: spaces },
    ],
  });
  TestBed.overrideComponent(SafeOutputsDialog, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/safe-outputs-dialog/safe-outputs-dialog.html", "utf8"),
    },
  });
  bridge.invoke.mockImplementation(async (command: string, args: Record<string, unknown>) => {
    if (command === "scripts_safe_outputs_preview") return PREVIEW;
    if (command === "scripts_safe_output_drop") return undefined;
    if (command === "scripts_safe_output_apply") return apply(args);
    throw new Error(`unexpected ${command}`);
  });
  const outputs = TestBed.inject(SafeOutputs);
  const fixture = TestBed.createComponent(SafeOutputsDialog);
  const root = fixture.nativeElement as HTMLElement;
  const settle = async () => {
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
  };
  await outputs.show("r1", "/r");
  await settle();
  const item = (id: number) => root.querySelector<HTMLElement>(`[data-testid=item-${id}]`)!;
  const click = async (id: number, name: RegExp) => {
    buttons(item(id), name)[0]!.click();
    await settle();
  };
  const applies = () => bridge.invoke.mock.calls.filter(([c]) => c === "scripts_safe_output_apply");
  return { outputs, root, item, click, applies, settle };
}

describe("SafeOutputsDialog", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  beforeEach(() => {
    bridge.invoke.mockReset();
    bridge.openUrl.mockClear();
  });

  it("lists each item with its target and content, the unsupported outputs and the local-run notice", async () => {
    const { root, item } = await setup(() => null);
    expect(root.querySelector("h2")?.textContent).toContain("triage.md");
    expect(root.querySelector("[data-testid=local-run]")?.textContent).toContain(NOTICE);
    expect(item(1).textContent).toContain("Create issue");
    expect(item(1).textContent).toContain("acme/app");
    expect(item(1).textContent).toContain("[ai] Flaky test");
    expect(item(1).textContent).toContain("It fails on CI");
    expect(item(2).textContent).toContain("acme/app #4");
    expect(item(3).querySelector("[data-testid=diff]")?.textContent).toContain(
      ".github/workflows/ci.yml",
    );
    const unsupported = root.querySelector("[data-testid=unsupported]")!;
    expect(unsupported.textContent).toContain("update-issue");
    expect(unsupported.textContent).toContain("unsupported");
  });

  it("applies only the approved item and shows its link on it", async () => {
    const { item, click, applies } = await setup(() => ({
      url: "https://github.com/acme/app/issues/10",
      note: null,
    }));
    await click(1, APPROVE);
    expect(applies()).toEqual([["scripts_safe_output_apply", { run: "r1", item: 1, dir: "/r" }]]);
    const result = item(1).querySelector("[data-testid=result]")!;
    expect(result.textContent).toContain("https://github.com/acme/app/issues/10");
    expect(buttons(item(1), APPROVE)).toEqual([]);
    expect(buttons(item(2), APPROVE)).toHaveLength(1);
    result.querySelector("button")!.click();
    expect(bridge.openUrl).toHaveBeenCalledWith("https://github.com/acme/app/issues/10");
  });

  it("a dropped item is not applied and cannot be approved anymore", async () => {
    const { item, click, applies } = await setup(() => null);
    await click(2, DROP);
    expect(item(2).textContent).toContain("dropped");
    expect(buttons(item(2), APPROVE)).toEqual([]);
    expect(applies()).toEqual([]);
    // The server is told, so a preview opened again does not offer it (#2200).
    expect(bridge.invoke).toHaveBeenCalledWith("scripts_safe_output_drop", { run: "r1", item: 2 });
  });

  it("shows the error of a failed apply on the item and lets it be tried again", async () => {
    const { item, click, applies } = await setup(() => {
      throw new Error("gh: HTTP 403");
    });
    await click(1, APPROVE);
    expect(item(1).querySelector("[data-testid=result]")?.textContent).toContain("gh: HTTP 403");
    expect(buttons(item(1), APPROVE).map((b) => b.textContent?.trim())).toEqual(["Try again"]);
    expect(applies()).toHaveLength(1);
  });

  it("has no approve-all: every approve button belongs to one item", async () => {
    const { root } = await setup(() => null);
    const approves = buttons(root, /approve/i);
    expect(approves).toHaveLength(3);
    expect(approves.every((b) => b.closest("[data-testid^=item-]"))).toBe(true);
    const outside = [...root.querySelectorAll("button")]
      .filter((b) => !b.closest("[data-testid^=item-]"))
      .map((b) => b.getAttribute("aria-label") ?? b.textContent?.trim());
    expect(outside.length).toBeGreaterThan(0);
    expect(outside.filter((name) => /approve|apply/i.test(name ?? ""))).toEqual([]);
  });

  it("keeps a refused item from being approved and says why", async () => {
    const { item, click, applies } = await setup(() => null);
    expect(item(3).textContent).toContain("refused: the changes touch .github/workflows/");
    expect(buttons(item(3), APPROVE)[0]!.disabled).toBe(true);
    await click(3, APPROVE);
    expect(applies()).toEqual([]);
  });

  it("Close writes nothing; the focus is inside, Escape closes and the focus goes back", async () => {
    const opener = focusOpener();
    const { root, outputs, applies, settle } = await setup(() => null);
    expectFocusInside(root);
    press("Escape");
    await vi.waitFor(() => expect(outputs.open()).toBeNull());
    await settle();
    expect(root.querySelector("dialog")).toBeNull();
    expect(applies()).toEqual([]);
    expect(document.activeElement).toBe(opener);
  });
});
