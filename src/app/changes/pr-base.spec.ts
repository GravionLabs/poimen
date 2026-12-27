// @vitest-environment jsdom
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { tauri } from "../core/tauri.mock";
import { PR_BASE_TTL_MS, PrBases } from "./pr-base";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));

let branch: string | null;
let base: string;
const lookups = () => tauri.calls("changes_pr_state").length;

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

beforeEach(() => {
  vi.useFakeTimers();
  tauri.reset();
  TestBed.resetTestingModule();
  branch = "feat/b";
  base = "feat/a";
  tauri.answer("repo_info", () => ({ "/repo": { branch, worktree: false } }));
  tauri.answer("changes_pr_state", () => ({ branch, prBase: base }));
});

afterEach(() => vi.useRealTimers());

describe("pull request base", () => {
  it("asks once for readers of one branch until the time is over", async () => {
    const bases = TestBed.inject(PrBases);
    expect(await Promise.all([bases.of("/repo"), bases.of("/repo")])).toEqual(["feat/a", "feat/a"]);
    expect(lookups()).toBe(1);
    base = "main";
    vi.advanceTimersByTime(PR_BASE_TTL_MS);
    expect(await bases.of("/repo")).toBe("main");
    expect(lookups()).toBe(2);
  });

  it("asks again for another branch", async () => {
    const bases = TestBed.inject(PrBases);
    await bases.of("/repo");
    branch = "feat/c";
    base = "feat/b";
    expect(await bases.of("/repo")).toBe("feat/b");
  });

  it("answers what the Changes tab has read last", async () => {
    const bases = TestBed.inject(PrBases);
    await bases.of("/repo");
    base = "main";
    await bases.read("/repo");
    expect(await bases.of("/repo")).toBe("main");
    expect(lookups()).toBe(2);
  });

  it("has none without a branch or when the lookup fails", async () => {
    const bases = TestBed.inject(PrBases);
    tauri.answer("changes_pr_state", () => {
      throw "gh failed";
    });
    expect(await bases.of("/repo")).toBeNull();
    branch = null;
    expect(await bases.of("/repo")).toBeNull();
    expect(lookups()).toBe(1);
  });
});
