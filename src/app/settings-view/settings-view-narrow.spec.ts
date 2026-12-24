// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed, type ComponentFixture } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { tauri } from "../core/tauri.mock";
import { UiState, UI_STORAGE } from "../core/ui-state";
import { provideAppearanceSettings } from "./appearance-settings";
import { overrideEditors } from "./settings-editors.mock";
import { SettingsView } from "./settings-view";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

/** The observers of the view; jsdom lays nothing out, so a test sets the width and reports it. */
let resized: (() => void)[] = [];
let width = 0;

beforeEach(() => {
  vi.spyOn(console, "warn").mockImplementation(() => undefined);
  resized = [];
  width = 900;
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(callback: () => void) {
        resized.push(callback);
      }
      observe(): void {}
      disconnect(): void {}
    },
  );
});

afterEach(() => {
  vi.unstubAllGlobals();
  TestBed.resetTestingModule();
  document.body.replaceChildren();
});

function setup(page: string | null = "explorer") {
  tauri.reset();
  TestBed.configureTestingModule({
    providers: [{ provide: UI_STORAGE, useValue: null }, provideAppearanceSettings()],
  });
  TestBed.overrideComponent(SettingsView, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      styleUrls: undefined,
      template: readFileSync("src/app/settings-view/settings-view.html", "utf8"),
    },
  });
  overrideEditors();
  const ui = TestBed.inject(UiState);
  if (page) ui.selectSettingsPage(page);
  const fixture = TestBed.createComponent(SettingsView);
  const host = fixture.nativeElement as HTMLElement;
  Object.defineProperty(host, "clientWidth", { get: () => width });
  document.body.append(host);
  fixture.detectChanges();
  return { fixture, host, ui };
}

async function resize(fixture: ComponentFixture<SettingsView>, to: number): Promise<void> {
  width = to;
  resized.forEach((report) => report());
  fixture.detectChanges();
  await fixture.whenStable();
  fixture.detectChanges();
}

const tree = (host: HTMLElement) => host.querySelector('[role="tree"]');
const list = (host: HTMLElement) => host.querySelector(".hx-settings-list");
const nav = (host: HTMLElement) => host.querySelector<HTMLElement>(".hx-settings-nav")!;
const heading = (host: HTMLElement) =>
  host.querySelector("h1")?.textContent!.replace(/\s+/g, " ").trim() ?? null;
const back = (host: HTMLElement) => host.querySelector<HTMLButtonElement>(".back-bar button");
const search = (host: HTMLElement) => host.querySelector<HTMLInputElement>('input[type="search"]')!;
const row = (host: HTMLElement, title: string) =>
  [...host.querySelectorAll<HTMLButtonElement>(".hx-settings-list button")].find(
    (b) => b.textContent!.trim() === title,
  )!;

describe("SettingsView in a narrow view", () => {
  it("shows the tree and the page from 640 px on, and one of them below", async () => {
    const { fixture, host } = setup();
    await resize(fixture, 640);
    expect(tree(host)).not.toBeNull();
    expect(heading(host)).toBe("Workspace › Explorer");
    expect(back(host)).toBeNull();

    await resize(fixture, 639);
    expect(tree(host)).toBeNull();
    expect(nav(host).hidden).toBe(true);
    expect(heading(host)).toBe("Workspace › Explorer");
    expect(back(host)).not.toBeNull();
  });

  it("goes back to the list and into a page again, with the focus on what is visible", async () => {
    const { fixture, host } = setup();
    await resize(fixture, 400);
    back(host)!.click();
    await resize(fixture, 400);
    expect(nav(host).hidden).toBe(false);
    expect(list(host)).not.toBeNull();
    expect(heading(host)).toBeNull();
    expect(back(host)).toBeNull();
    expect(document.activeElement).toBe(search(host));

    row(host, "Snippets").click();
    await resize(fixture, 400);
    expect(heading(host)).toBe("Workspace › Snippets");
    expect(document.activeElement).toBe(back(host));
  });

  it("keeps the page, the search text and the collapsed groups in both directions", async () => {
    const { fixture, host, ui } = setup();
    ui.setSettingsCollapsed(["backend"]);
    search(host).value = "explorer";
    search(host).dispatchEvent(new Event("input"));
    for (const to of [400, 900]) {
      await resize(fixture, to);
      expect(heading(host)).toBe("Workspace › Explorer");
      expect(search(host).value).toBe("explorer");
      expect([...ui.settingsCollapsed()]).toEqual(["backend"]);
    }
  });

  it("shows the page it left when the list view gets wide", async () => {
    const { fixture, host, ui } = setup();
    await resize(fixture, 400);
    back(host)!.click();
    await resize(fixture, 900);
    expect(heading(host)).toBe("Workspace › Explorer");
    expect(ui.settingsPage()).toBe("explorer");
  });

  it("opens a deep link over the list", async () => {
    const { fixture, host, ui } = setup();
    await resize(fixture, 400);
    back(host)!.click();
    ui.selectSettingsPage("explorer");
    await resize(fixture, 400);
    expect(heading(host)).toBe("Workspace › Explorer");
  });

  it("starts with the list while no page was chosen", async () => {
    const { fixture, host } = setup(null);
    await resize(fixture, 400);
    expect(list(host)).not.toBeNull();
    expect(back(host)).toBeNull();
  });

  it("keeps its layout while the view is hidden", async () => {
    const { fixture, host } = setup();
    await resize(fixture, 400);
    await resize(fixture, 0);
    expect(tree(host)).toBeNull();
    expect(back(host)).not.toBeNull();
  });
});
