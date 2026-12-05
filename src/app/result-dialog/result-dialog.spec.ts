// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { ResultDialog as ResultState } from "../core/result-dialog";
import { expectFocusInside, focusOpener, press } from "../ui/dialog-shell/dialog-contract";
import { ResultDialog } from "./result-dialog";

function setup(action?: { label: string; run: () => void }, cancelDefault?: boolean) {
  TestBed.resetTestingModule();
  TestBed.overrideComponent(ResultDialog, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/result-dialog/result-dialog.html", "utf8"),
    },
  });
  const state = TestBed.inject(ResultState);
  const fixture = TestBed.createComponent(ResultDialog);
  fixture.detectChanges();
  state.show({ title: "Teardown", summary: "It ran.", text: "out", action, cancelDefault });
  fixture.detectChanges();
  return { state, fixture, root: fixture.nativeElement as HTMLElement };
}

describe("ResultDialog", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  it("lists the rows with their label and state (#1440)", () => {
    const { state, fixture, root } = setup();
    expect(root.querySelector(".rows")).toBeNull();
    state.show({
      title: "Clean up task x",
      summary: "Removes…",
      text: "",
      rows: [
        { label: "o/api (feat/1-x)", detail: "merged (PR #11)" },
        { label: "o/web (feat/1-x)", detail: "not merged" },
      ],
    });
    fixture.detectChanges();
    const rows = [...root.querySelectorAll(".rows li")].map((li) => [
      li.querySelector(".row-label")?.textContent,
      li.querySelector(".row-detail")?.textContent,
    ]);
    expect(rows).toEqual([
      ["o/api (feat/1-x)", "merged (PR #11)"],
      ["o/web (feat/1-x)", "not merged"],
    ]);
    expect(root.querySelector(".output")).toBeNull();
  });

  it("shows nothing until a result is shown", () => {
    const { state, fixture, root } = setup();
    state.close();
    fixture.detectChanges();
    expect(root.querySelector("dialog")).toBeNull();
  });

  it("takes the focus on Close, Escape closes and the focus goes back", async () => {
    const opener = focusOpener();
    const { state, fixture, root } = setup();
    await fixture.whenStable();
    expectFocusInside(root);
    expect(root.querySelector("h2")?.textContent).toBe("Teardown");
    expect(document.activeElement?.textContent).toContain("Close");
    press("Escape");
    expect(state.content()).toBeNull();
    fixture.detectChanges();
    expect(document.activeElement).toBe(opener);
  });

  it("with an action the action is the primary button on the right and has the focus", async () => {
    const run = vi.fn();
    const { fixture, root } = setup({ label: "Run again", run });
    await fixture.whenStable();
    const buttons = [...root.querySelectorAll<HTMLButtonElement>(".dialog-buttons button")];
    expect(buttons.map((b) => b.textContent?.trim())).toEqual(["Close", "Run again"]);
    expect(document.activeElement).toBe(buttons[1]);
  });

  it("with cancelDefault Close has the focus and Enter does not run the action (#1440)", async () => {
    const run = vi.fn();
    const { state, fixture, root } = setup({ label: "Remove task", run }, true);
    await fixture.whenStable();
    const buttons = [...root.querySelectorAll<HTMLButtonElement>(".dialog-buttons button")];
    expect(buttons.map((b) => b.textContent?.trim())).toEqual(["Close", "Remove task"]);
    expect(document.activeElement).toBe(buttons[0]);
    root
      .querySelector<HTMLElement>(".summary")
      ?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    expect(run).not.toHaveBeenCalled();
    expect(state.content()).not.toBeNull();
  });
});
