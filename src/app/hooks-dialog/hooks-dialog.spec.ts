// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { HooksOffer, type HookStatus } from "../core/hooks-offer";
import { Onboarding } from "../onboarding/onboarding";
import { HooksDialog } from "./hooks-dialog";
import { HooksInfo } from "./hooks-info";
import { expectFocusInside, focusOpener, press } from "../ui/dialog-shell/dialog-contract";

function setup(
  missing: string[],
  error: string | null = null,
  setupHides = false,
  accounts: HookStatus[] = [],
) {
  const offer = {
    missing: signal(missing),
    accounts: signal(accounts),
    visible: signal(missing.length > 0),
    busy: signal(false),
    error: signal(error),
    install: vi.fn(),
    dismiss: vi.fn(),
  };
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: HooksOffer, useValue: offer },
      {
        provide: Onboarding,
        useValue: { hidesHooksOffer: signal(setupHides) },
      },
    ],
  });
  TestBed.overrideComponent(HooksDialog, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/hooks-dialog/hooks-dialog.html", "utf8"),
    },
  });
  TestBed.overrideComponent(HooksInfo, {
    set: {
      templateUrl: undefined,
      template: readFileSync("src/app/hooks-dialog/hooks-info.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(HooksDialog);
  fixture.detectChanges();
  return { offer, fixture, root: fixture.nativeElement as HTMLElement };
}

describe("HooksDialog", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  it("renders nothing without an offer", () => {
    expect(setup([]).root.querySelector("dialog")).toBeNull();
  });

  it("shows the hook state of each account (#1602)", () => {
    const { root } = setup(["copilot"], null, false, [
      { agent: "claude", account: "work", state: "installed" },
      { agent: "claude", account: "home", state: "missing" },
    ]);
    const rows = [...root.querySelectorAll('[aria-label="Hooks per account"] li')].map((li) =>
      li.textContent?.replace(/\s+/g, " ").trim(),
    );
    expect(rows).toEqual(["Claude Code · work ✓ installed", "Claude Code · home ! missing"]);
  });

  it("stays away while the setup makes the offer (#1443)", () => {
    expect(setup(["claude"], null, true).root.querySelector("dialog")).toBeNull();
  });

  it("names the agents and wires both buttons", () => {
    const { offer, root } = setup(["claude", "copilot"]);
    expect(root.querySelectorAll(".agents li").length).toBe(2);
    expect(root.textContent).toContain("Claude Code");
    root.querySelector<HTMLButtonElement>(".confirm")!.click();
    expect(offer.install).toHaveBeenCalled();
    root.querySelector<HTMLButtonElement>(".cancel")!.click();
    expect(offer.dismiss).toHaveBeenCalled();
  });

  it("says that the same step registers the MCP server and how to remove it", () => {
    const text = setup(["claude"]).root.querySelector(".mcp")?.textContent ?? "";
    expect(text).toContain("poimen mcp");
    expect(text).toContain("integration uninstall");
  });

  it("says that running agents pick up the hooks only after a restart", () => {
    expect(setup(["copilot"]).root.querySelector(".restart")?.textContent).toContain(
      "start it again",
    );
  });

  it("shows an install error", () => {
    expect(setup(["claude"], "boom").root.querySelector(".error")?.textContent).toContain("boom");
  });

  it("takes the focus, the primary button is focused so Enter installs, Escape dismisses and the focus goes back", async () => {
    const opener = focusOpener();
    const { offer, fixture, root } = setup(["claude"]);
    await fixture.whenStable();
    expectFocusInside(root);
    // Enter activates the focused primary button without a click first.
    expect(document.activeElement?.classList.contains("confirm")).toBe(true);
    press("Escape");
    expect(offer.dismiss).toHaveBeenCalledTimes(1);
    offer.visible.set(false);
    fixture.detectChanges();
    expect(document.activeElement).toBe(opener);
  });
});
