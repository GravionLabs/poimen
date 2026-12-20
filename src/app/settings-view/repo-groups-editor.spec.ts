// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import type { EntryState, RepoGroup } from "../core/repo-groups-model";
import { TaskStarter } from "../core/task-start";
import { tauri } from "../core/tauri.mock";
import { RepoGroupsEditor } from "./repo-groups-editor";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

const API: RepoGroup = { name: "api", repos: ["acme/api", "acme/web"] };
const STATES: Record<string, EntryState> = {
  "acme/api": "cloned",
  "acme/web": "not-cloned",
  gone: "invalid",
};

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

afterEach(() => TestBed.resetTestingModule());

async function setup(repoGroups: RepoGroup[] = [API]) {
  tauri.reset();
  tauri.answer("set_repo_groups", () => null);
  tauri.answer("repo_group_states", () => STATES);
  TestBed.resetTestingModule();
  TestBed.overrideComponent(RepoGroupsEditor, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      styleUrls: undefined,
      template: readFileSync("src/app/settings-view/repo-groups-editor.html", "utf8"),
    },
  });
  TestBed.inject(SettingsStore)["_settings"].set({ ...DEFAULT_SETTINGS, repoGroups });
  const fixture = TestBed.createComponent(RepoGroupsEditor);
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

describe("RepoGroupsEditor", () => {
  it("lists the groups with their repositories", async () => {
    const { host } = await setup();
    const row = host.querySelector(".row-item")!.textContent!;
    expect(row).toContain("api");
    expect(row).toContain("acme/api, acme/web");
  });

  it("shows an entry without a clone or without owner/repo and keeps it on save", async () => {
    const { host, button, settle, fixture } = await setup([
      { name: "api", repos: ["acme/web", "gone"] },
    ]);
    button("Edit api").click();
    await settle();
    const rows = [...host.querySelectorAll(".entries .row-item")].map((r) => r.textContent ?? "");
    expect(rows[0]).toContain("not cloned");
    expect(rows[1]).toContain("not owner/repo");
    button("Save group").click();
    await settle();
    fixture.detectChanges();
    expect(tauri.calls("set_repo_groups")).toEqual([
      { groups: [{ name: "api", repos: ["acme/web", "gone"] }] },
    ]);
  });

  it("adds a group and writes only repoGroups", async () => {
    const { host, button, type, fixture, settle } = await setup([]);
    expect(host.textContent).toContain("No repository groups yet");
    button("Add group").click();
    fixture.detectChanges();
    expect(button("Save group").disabled).toBe(true);
    type("group-name", " backend ");
    type("group-entry", "acme/api");
    button("Add").click();
    fixture.detectChanges();
    button("Save group").click();
    await settle();
    expect(tauri.calls("set_repo_groups")).toEqual([
      { groups: [{ name: "backend", repos: ["acme/api"] }] },
    ]);
  });

  it("refuses an entry that is not owner/repo, a repeated entry and a repeated name", async () => {
    const { host, button, type, fixture } = await setup();
    button("Edit api").click();
    fixture.detectChanges();
    type("group-entry", "nonsense");
    expect(host.textContent).toContain("Use owner/repo");
    expect(button("Add").disabled).toBe(true);
    type("group-entry", "acme/api");
    expect(host.textContent).toContain("Already in the group");
    button("Cancel").click();
    fixture.detectChanges();
    button("Add group").click();
    fixture.detectChanges();
    type("group-name", "api");
    expect(host.textContent).toContain('Another group is "api"');
    expect(button("Save group").disabled).toBe(true);
  });

  it("starts a multi-repo task with the repositories of a group", async () => {
    const { button } = await setup();
    button("Start multi-repo task for api").click();
    expect(TestBed.inject(TaskStarter).multi()).toEqual(["acme/api", "acme/web"]);
  });

  it("removes a group", async () => {
    const { button, settle } = await setup([API, { name: "other", repos: [] }]);
    button("Remove api").click();
    await settle();
    expect(tauri.calls("set_repo_groups")).toEqual([{ groups: [{ name: "other", repos: [] }] }]);
  });

  it("keeps an unsaved group and repository entry when the page is left", async () => {
    const { button, type, fixture } = await setup();
    button("Edit api").click();
    fixture.detectChanges();
    type("group-name", "backend");
    type("group-entry", "acme/cli");
    fixture.destroy();
    const back = TestBed.createComponent(RepoGroupsEditor);
    back.detectChanges();
    const page = back.nativeElement as HTMLElement;
    expect(page.querySelector<HTMLInputElement>('[name="group-name"]')!.value).toBe("backend");
    expect(page.querySelector<HTMLInputElement>('[name="group-entry"]')!.value).toBe("acme/cli");
  });
});
