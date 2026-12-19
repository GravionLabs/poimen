// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import type { SourceRoot } from "../core/source-roots-model";
import { tauri } from "../core/tauri.mock";
import { SourceRootsEditor } from "./source-roots-editor";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

const ACME: SourceRoot = { path: "~/src/acme", provider: "github", url: "https://github.com/acme" };

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

afterEach(() => TestBed.resetTestingModule());

async function setup(sourceRoots: SourceRoot[] = [ACME]) {
  tauri.reset();
  tauri.answer("set_source_roots", () => null);
  TestBed.resetTestingModule();
  TestBed.overrideComponent(SourceRootsEditor, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      styleUrls: undefined,
      template: readFileSync("src/app/settings-view/source-roots-editor.html", "utf8"),
    },
  });
  TestBed.inject(SettingsStore)["_settings"].set({ ...DEFAULT_SETTINGS, sourceRoots });
  const fixture = TestBed.createComponent(SourceRootsEditor);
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
  const settle = async () => {
    await fixture.whenStable();
    fixture.detectChanges();
  };
  await settle();
  return { fixture, host, button, type, settle };
}

describe("SourceRootsEditor", () => {
  it("lists the roots with provider and URL", async () => {
    const { host } = await setup();
    const row = host.querySelector(".row-item")!.textContent!;
    expect(row).toContain("~/src/acme");
    expect(row).toContain("GitHub: https://github.com/acme");
  });

  it("adds a root and writes only sourceRoots", async () => {
    const { host, button, type, fixture, settle } = await setup([]);
    expect(host.textContent).toContain("No source roots yet");
    button("Add source root").click();
    fixture.detectChanges();
    expect(button("Save root").disabled).toBe(true);
    type("root-path", " ~/src/acme ");
    type("root-url", "https://github.com/acme");
    button("Save root").click();
    await settle();
    expect(tauri.calls("set_source_roots")).toEqual([{ roots: [ACME] }]);
  });

  it("refuses a relative path, a URL of the wrong shape and a repeated path", async () => {
    const { host, button, type, fixture } = await setup();
    button("Add source root").click();
    fixture.detectChanges();
    type("root-path", "src/acme");
    expect(host.textContent).toContain("Use an absolute path");
    type("root-path", "~/src/acme");
    expect(host.textContent).toContain("Another root has this path");
    type("root-url", "https://github.com/acme/web");
    expect(host.textContent).toContain("Use https://github.com/<owner>");
    expect(button("Save root").disabled).toBe(true);
  });

  it("edits a root in place", async () => {
    const { button, type, settle, fixture } = await setup();
    button("Edit ~/src/acme").click();
    fixture.detectChanges();
    type("root-url", "https://github.com/acme2");
    button("Save root").click();
    await settle();
    expect(tauri.calls("set_source_roots")).toEqual([
      { roots: [{ ...ACME, url: "https://github.com/acme2" }] },
    ]);
  });

  it("removes a root", async () => {
    const { button, settle } = await setup();
    button("Remove ~/src/acme").click();
    await settle();
    expect(tauri.calls("set_source_roots")).toEqual([{ roots: [] }]);
  });

  it("keeps an unsaved root when the page is left", async () => {
    const { button, type, fixture } = await setup([]);
    button("Add source root").click();
    fixture.detectChanges();
    type("root-path", "~/src/new");
    fixture.destroy();
    const back = TestBed.createComponent(SourceRootsEditor);
    back.detectChanges();
    const page = back.nativeElement as HTMLElement;
    expect(page.querySelector<HTMLInputElement>('[name="root-path"]')!.value).toBe("~/src/new");
  });
});
