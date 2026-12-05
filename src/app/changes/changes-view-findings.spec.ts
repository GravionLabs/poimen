// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { Attention } from "../core/attention";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE, type UiStorage } from "../core/ui-state";
import type { ChangeList, FileContent } from "./changes";
import { Changes } from "./changes";
import { ChangesView } from "./changes-view";
import { Findings } from "./findings";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

const file = (path: string, binary: boolean) => ({
  path,
  old_path: null,
  status: "modified" as const,
  additions: 1,
  deletions: 1,
  binary,
  staged: false,
  conflicted: false,
});
const LIST: ChangeList = {
  base: "origin/release/next",
  scope: "base",
  from: "abc123",
  files: [file("src/a.ts", false), file("c.bin", true)],
};
const CONTENT: Record<string, FileContent> = {
  "src/a.ts": { state: "text", old: "1\n2\n3\n", new: "1\n2\n3\n4\n" },
  "c.bin": { state: "binary" },
};

beforeEach(() => tauri.reset());
afterEach(() => TestBed.resetTestingModule());

describe("findings in the combined diff", () => {
  it("keeps the findings of the section in view after scrolling from a binary file", async () => {
    tauri.answer("changes_list", () => LIST);
    tauri.answer("changes_file", (args) => CONTENT[args?.["path"] as string]);
    const store: Record<string, string> = {};
    const storage: UiStorage = {
      getItem: (k) => store[k] ?? null,
      setItem: (k, v) => void (store[k] = v),
    } as UiStorage;
    TestBed.configureTestingModule({
      providers: [
        { provide: UI_STORAGE, useValue: storage },
        { provide: SpacesStore, useValue: { panes: signal(new Map()) } },
        { provide: Attention, useValue: new Attention() },
      ],
    });
    const f = TestBed.createComponent(ChangesView);
    f.componentRef.setInput("dir", "/repo");
    // Wait until the list is read, not for a time.
    for (let i = 0; i < 50 && !f.debugElement.injector.get(Changes).list(); i++) {
      await new Promise<void>((r) => queueMicrotask(r));
      f.detectChanges();
      await f.whenStable();
    }
    expect(f.debugElement.injector.get(Changes).list()).not.toBeNull();
    const injector = f.debugElement.injector;
    injector.get(Findings).result.set({
      state: "ok",
      head: "h",
      stale: false,
      findings: {
        version: 1,
        sha: "h",
        source: "test",
        findings: [{ severity: "note", title: "T", why: "W", file: "src/a.ts", line: 3 }],
      },
    });
    const view = f.componentInstance as unknown as {
      all: { set(v: boolean): void };
      marksFor(path: string | null): { start: number }[];
    };
    view.all.set(true);
    // The single view last read the binary file; the scroll then marks src/a.ts in view.
    await injector.get(Changes).select("c.bin");
    injector.get(Changes).selected.set("src/a.ts");
    expect(view.marksFor("src/a.ts").map((m) => m.start)).toEqual([3]);
  });
});
