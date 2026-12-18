// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { TauriBridge } from "../core/tauri";
import { SafeOutputRuns } from "./safe-output-runs";

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

describe("SafeOutputRuns (Runs view)", () => {
  it("shows a lost preview without a way to apply it", async () => {
    const invoke = vi.fn(async () => [{ run: "r9", workflow: "", triggered: true, lost: true }]);
    TestBed.configureTestingModule({
      providers: [{ provide: TauriBridge, useValue: { invoke, listen: vi.fn() } }],
    });
    const fixture = TestBed.createComponent(SafeOutputRuns);
    await fixture.whenStable();
    const row = (fixture.nativeElement as HTMLElement).querySelector("li")!;
    expect(row.textContent).toContain("r9");
    expect(row.textContent).toContain("lost");
    expect(row.querySelector("button")).toBeNull();
  });
});
