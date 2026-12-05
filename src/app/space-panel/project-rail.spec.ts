// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE, UiState } from "../core/ui-state";
import { ProjectRail } from "./project-rail";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

beforeEach(() => tauri.reset());

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

function setup() {
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({ providers: [{ provide: UI_STORAGE, useValue: null }] });
  TestBed.overrideComponent(ProjectRail, { set: { styleUrl: undefined, styles: [] } });
  const fixture = TestBed.createComponent(ProjectRail);
  const ui = TestBed.inject(UiState);
  fixture.detectChanges();
  const root = fixture.nativeElement as HTMLElement;
  const button = () => root.querySelector<HTMLButtonElement>("button")!;
  return { fixture, ui, root, button };
}

describe("project rail", () => {
  it("is a small right rail with one item named Project and its shortcut", () => {
    const { root, button } = setup();
    const bar = root.querySelector("hx-activity-bar")!;

    expect(button().getAttribute("aria-label")).toMatch(/^Project \(.+\)$/);
    expect(bar.classList.contains("hx-activity-bar-end")).toBe(true);
    expect(bar.classList.contains("hx-activity-bar-small")).toBe(true);
    expect(root.querySelectorAll("button").length).toBe(1);
  });

  it("is marked only while the panel is open", () => {
    const { fixture, ui, button } = setup();
    expect(button().getAttribute("aria-pressed")).toBe("false");

    ui.spacePanel.toggle();
    fixture.detectChanges();
    expect(button().getAttribute("aria-pressed")).toBe("true");
  });

  it("toggles the panel on a click and collapses it with the next one", () => {
    const { fixture, ui, button } = setup();
    button().click();
    expect(ui.spacePanel.open()).toBe(true);

    fixture.detectChanges();
    button().click();
    expect(ui.spacePanel.open()).toBe(false);
  });

  it("is one tab stop a keyboard reaches and a native button activates", () => {
    const { button } = setup();
    expect(button().tagName).toBe("BUTTON");
    expect(button().tabIndex).toBe(0);
  });
});
