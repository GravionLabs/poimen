// @vitest-environment jsdom
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { PrBases } from "../changes/pr-base";
import { TauriBridge } from "../core/tauri";
import { tauri } from "../core/tauri.mock";
import { GitStatus } from "./git-status";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));

/** Branch B is stacked on A: against `feat/a` only B's file differs. */
function stacked(): void {
  tauri.answer("repo_info", () => ({
    "/repo": { branch: "feat/b", worktree: false },
  }));
  tauri.answer("changes_pr_state", () => ({
    branch: "feat/b",
    prBase: "feat/a",
  }));
  tauri.answer("changes_list", (args) => ({
    base: "",
    scope: "base",
    from: "a",
    files: (args?.["prBase"] === "feat/a" ? ["b.ts"] : ["a.ts", "b.ts"]).map((path) => ({
      path,
      status: "modified",
    })),
  }));
}

const status = () => new GitStatus(TestBed.inject(TauriBridge), TestBed.inject(PrBases));

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

beforeEach(() => {
  tauri.reset();
  TestBed.resetTestingModule();
});

describe("file tree: git marks", () => {
  it("marks only the files of a stacked pull request", async () => {
    stacked();
    const git = status();
    await git.refresh("/repo");
    expect([...git.marks("/repo").files.keys()]).toEqual(["b.ts"]);
  });
});
