// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { StartGate, type StartGateQuestion } from "../core/start-gate";
import { expectFocusInside, focusOpener, press } from "../ui/dialog-shell/dialog-contract";
import { StartGateDialog } from "./start-gate-dialog";

function setup(question: StartGateQuestion | null) {
  TestBed.resetTestingModule();
  const current = signal(question);
  TestBed.configureTestingModule({
    providers: [{ provide: StartGate, useValue: { current } }],
  });
  TestBed.overrideComponent(StartGateDialog, {
    set: {
      templateUrl: undefined,
      template: readFileSync("src/app/start-gate-dialog/start-gate-dialog.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(StartGateDialog);
  fixture.detectChanges();
  return { current, fixture, root: fixture.nativeElement as HTMLElement };
}

describe("StartGateDialog", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  it("shows nothing without a question", () => {
    expect(setup(null).root.querySelector(".dialog")).toBeNull();
  });

  it("shows window, utilization and reset time and answers with the buttons and Escape", () => {
    const opener = focusOpener();
    const answer = vi.fn();
    const { current, fixture, root } = setup({
      reasons: ["Claude 5h at 86 %, resets 09:50"],
      answer,
    });
    expect(root.textContent).toContain("Claude 5h at 86 %, resets 09:50");
    expectFocusInside(root);
    root.querySelector<HTMLButtonElement>(".allow")!.click();
    root.querySelector<HTMLButtonElement>(".deny")!.click();
    press("Escape");
    expect(answer.mock.calls).toEqual([[true], [false], [false]]);
    current.set(null);
    fixture.detectChanges();
    expect(root.querySelector("dialog")).toBeNull();
    expect(document.activeElement).toBe(opener);
  });
});
