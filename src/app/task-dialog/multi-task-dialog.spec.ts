// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import { TaskStarter } from "../core/task-start";
import {
  dialogOf,
  expectFocusInside,
  focusOpener,
  press,
} from "../ui/dialog-shell/dialog-contract";
import { MultiTaskDialog } from "./multi-task-dialog";

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

function setup(initial: string[] = ["acme/api", "acme/web"], attach = false, error?: string) {
  const startMulti = vi.fn(async () => error ?? null);
  const closed = vi.fn();
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: TaskStarter, useValue: { startMulti } },
      {
        provide: SettingsStore,
        useValue: {
          settings: signal({
            ...DEFAULT_SETTINGS,
            repoGroups: [{ name: "shop", repos: ["acme/api", "acme/cart", "bad"] }],
          }),
        },
      },
    ],
  });
  TestBed.overrideComponent(MultiTaskDialog, {
    set: {
      templateUrl: undefined,
      template: readFileSync("src/app/task-dialog/multi-task-dialog.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(MultiTaskDialog);
  fixture.componentRef.setInput("initial", initial);
  fixture.componentInstance.closed.subscribe(closed);
  if (attach) document.body.append(fixture.nativeElement);
  fixture.detectChanges();
  const host = fixture.nativeElement as HTMLElement;
  const button = (label: string) =>
    [...host.querySelectorAll<HTMLButtonElement>("button")].find(
      (b) => b.textContent?.trim() === label || b.getAttribute("aria-label") === label,
    )!;
  const type = (name: string, value: string) => {
    const el = host.querySelector<HTMLInputElement>(`[name="${name}"]`)!;
    el.value = value;
    el.dispatchEvent(new Event("input"));
    fixture.detectChanges();
  };
  return { fixture, host, button, type, startMulti, closed };
}

describe("MultiTaskDialog", () => {
  it("keeps the keyboard contract: focus inside, Escape closes, focus returns", async () => {
    document.body.replaceChildren();
    const opener = focusOpener();
    const { fixture, host, closed } = setup(undefined, true);
    await fixture.whenStable();
    fixture.detectChanges();
    expect(dialogOf(host)).toBeTruthy();
    expectFocusInside(host);
    press("Escape");
    expect(closed).toHaveBeenCalled();
    fixture.destroy();
    expect(document.activeElement).toBe(opener);
  });

  it("lists the repositories and needs a branch and two repositories", () => {
    const { host, button, type, fixture } = setup(["acme/api"]);
    expect(host.textContent).toContain("acme/api");
    expect(host.textContent).toContain("at least two repositories");
    type("task-entry", "acme/web");
    button("Add").click();
    fixture.detectChanges();
    expect(button("Start task").disabled).toBe(true);
    type("task-branch", "feat/x");
    expect(button("Start task").disabled).toBe(false);
    type("task-branch", "bad branch");
    expect(host.textContent).toContain("Not a valid branch name");
    expect(button("Start task").disabled).toBe(true);
  });

  it("adds the repositories of a group without repeats or malformed entries", () => {
    const { fixture, host } = setup();
    fixture.componentInstance["addGroup"]("shop");
    fixture.detectChanges();
    const names = [...host.querySelectorAll(".repo-name")].map((e) => e.textContent);
    expect(names).toEqual(["acme/api", "acme/web", "acme/cart"]);
  });

  it("starts the task with the base per repository and the issue, then closes", async () => {
    const { fixture, button, type, startMulti, closed } = setup();
    type("task-branch", "feat/x");
    type("task-issue", "#12");
    type("base-acme/web", "develop");
    button("Start task").click();
    await fixture.whenStable();
    expect(startMulti).toHaveBeenCalledWith({
      branch: "feat/x",
      repos: [
        { repo: "acme/api", base: "" },
        { repo: "acme/web", base: "develop" },
      ],
      issue: 12,
    });
    expect(closed).toHaveBeenCalled();
  });

  it("stays open and shows which repository failed", async () => {
    const { fixture, host, button, type, closed } = setup(
      undefined,
      false,
      "Start multi-repo task: acme/web: no such base",
    );
    type("task-branch", "feat/x");
    button("Start task").click();
    await fixture.whenStable();
    fixture.detectChanges();
    expect(host.textContent).toContain("acme/web: no such base");
    expect(closed).not.toHaveBeenCalled();
  });
});
