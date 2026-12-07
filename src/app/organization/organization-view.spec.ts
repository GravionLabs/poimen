// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { orgTab } from "../core/org-tab";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import { SpaceActions } from "../core/space-actions";
import { TauriBridge } from "../core/tauri";
import type { RepoListResult } from "../explorer/repo-list-model";
import { OrganizationView } from "./organization-view";
import { resultText, stateText } from "./organization-model";

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

const ROOT = "/src/acme";

function listing(cloned: boolean): RepoListResult {
  return {
    path: ROOT,
    provider: "github",
    url: "https://github.com/acme",
    dir: ROOT,
    truncated: false,
    repos: [
      { name: "app", folder: "app", cloned: true, cloned_path: `${ROOT}/app`, archived: false },
      { name: "lib", folder: "lib", cloned: true, cloned_path: `${ROOT}/lib`, archived: false },
      { name: "site", folder: "site", cloned, archived: false },
    ],
  };
}

function setup(over: Record<string, () => unknown> = {}) {
  let cloned = false;
  let progress: ((p: unknown) => void) | undefined;
  const invoke = vi.fn(async (command: string) => {
    if (over[command]) return over[command]();
    switch (command) {
      case "repo_list":
        return listing(cloned);
      case "repo_info":
        return {
          [`${ROOT}/app`]: { branch: "main", worktree: false, dirty: 2, ahead: 1, behind: 3 },
          [`${ROOT}/lib`]: { branch: "dev", worktree: false, dirty: 0 },
        };
      case "repo_clone":
        cloned = true;
        return { path: `${ROOT}/site`, cloned: true };
      case "git_fetch_all":
        progress?.({ done: 1, total: 2, path: `${ROOT}/app` });
        return {
          results: [
            { path: `${ROOT}/app`, state: "updated" },
            { path: `${ROOT}/lib`, state: "failed", reason: "no network\nmore" },
          ],
          updated: 1,
          current: 0,
          failed: 1,
        };
    }
    return undefined;
  });
  const listen = vi.fn(async (_event: string, handler: (p: unknown) => void) => {
    progress = handler;
    return () => undefined;
  });
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: TauriBridge, useValue: { invoke, listen } },
      { provide: SpaceActions, useValue: { create: vi.fn() } },
      {
        provide: SettingsStore,
        useValue: {
          settings: signal({
            ...DEFAULT_SETTINGS,
            sourceRoots: [{ path: ROOT, provider: "github", url: "https://github.com/acme" }],
          }),
        },
      },
    ],
  });
  TestBed.overrideComponent(OrganizationView, {
    set: {
      templateUrl: undefined,
      template: readFileSync("src/app/organization/organization-view.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(OrganizationView);
  fixture.componentInstance.tab = orgTab(ROOT);
  fixture.detectChanges();
  const host = fixture.nativeElement as HTMLElement;
  const settle = async () => {
    for (let i = 0; i < 4; i++) {
      await fixture.whenStable();
      for (let n = 0; n < 5; n++) await Promise.resolve();
      fixture.detectChanges();
    }
  };
  const rows = () => [...host.querySelectorAll("li")];
  const text = (el: Element) => el.textContent!.replace(/\s+/g, " ").trim();
  return { fixture, host, invoke, settle, rows, text, emit: (p: unknown) => progress?.(p) };
}

describe("OrganizationView", () => {
  it("lists clones with their git state and the missing repository with Clone", async () => {
    const { host, rows, text, settle, invoke } = setup();
    await settle();
    expect(invoke).toHaveBeenCalledWith("repo_list", { path: ROOT });
    expect(invoke).toHaveBeenCalledWith("repo_info", { dirs: [`${ROOT}/app`, `${ROOT}/lib`] });
    expect(host.textContent).toContain("GitHub");
    expect(text(rows()[0])).toContain("main ↑1 ↓3");
    expect(text(rows()[0])).toContain("2 changed");
    expect(text(rows()[1])).toContain("dev");
    expect(rows()[1].querySelector('[data-testid="dirty"]')).toBeNull();
    expect(rows()[2].querySelector("button.clone")).not.toBeNull();
  });

  it("clones a repository and reads the list again", async () => {
    const { rows, settle, invoke } = setup();
    await settle();
    rows()[2].querySelector<HTMLButtonElement>("button.clone")!.click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("repo_clone", { path: ROOT, name: "site" });
    expect(rows()[2].querySelector("button.clone")).toBeNull();
  });

  it("shows a clone error in the row", async () => {
    const { rows, settle, text } = setup({
      repo_clone: () => {
        throw new Error("auth failed");
      },
    });
    await settle();
    rows()[2].querySelector<HTMLButtonElement>("button.clone")!.click();
    await settle();
    expect(text(rows()[2])).toContain("auth failed");
    expect(rows()[2].querySelector("button.clone")).not.toBeNull();
  });

  it("fetches all with progress, one result per repository and a failure that stops no one", async () => {
    const { host, rows, settle, text, invoke, emit } = setup();
    await settle();
    host.querySelector<HTMLButtonElement>("button.fetch-all")!.click();
    emit({ done: 1, total: 2, path: `${ROOT}/app` });
    await settle();
    expect(invoke).toHaveBeenCalledWith("git_fetch_all", { dir: ROOT });
    expect(text(rows()[0])).toContain("Fetched: updated");
    expect(text(rows()[1])).toContain("Fetch failed: no network");
    expect(text(rows()[1])).not.toContain("more");
    expect(host.querySelector('[data-testid="progress"]')).toBeNull();
    // the git state is read again
    expect(invoke.mock.calls.filter(([c]) => c === "repo_info")).toHaveLength(2);
  });

  it("shows the progress while fetching", async () => {
    let finish: (v: unknown) => void = () => undefined;
    const pending = new Promise((r) => (finish = r));
    const { host, settle, emit, fixture } = setup({ git_fetch_all: () => pending });
    await settle();
    host.querySelector<HTMLButtonElement>("button.fetch-all")!.click();
    emit({ done: 1, total: 2, path: "x" });
    fixture.detectChanges();
    expect(host.querySelector('[data-testid="progress"]')?.textContent).toContain("1 of 2");
    finish({ results: [], updated: 0, current: 0, failed: 0 });
    await settle();
    expect(host.querySelector('[data-testid="progress"]')).toBeNull();
  });

  it("shows one error state with the server's fix when the list fails", async () => {
    const { host, settle } = setup({
      repo_list: () => {
        throw new Error("gh is not logged in: run gh auth login");
      },
    });
    await settle();
    expect(host.querySelector(".list-error")?.textContent).toContain("gh auth login");
    expect(host.querySelector("ul.repos")).toBeNull();
  });
});

describe("organization model", () => {
  it("writes the state and the result", () => {
    expect(stateText(undefined)).toBe("");
    expect(stateText({ branch: null, worktree: false })).toBe("detached");
    expect(resultText({ path: "p", state: "current" })).toBe("Fetched: up to date");
  });
});
