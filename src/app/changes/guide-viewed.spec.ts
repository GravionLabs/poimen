// @vitest-environment jsdom
import { signal } from "@angular/core";
import {
  TestBed,
  getTestBed,
  type ComponentFixture,
} from "@angular/core/testing";
import {
  BrowserTestingModule,
  platformBrowserTesting,
} from "@angular/platform-browser/testing";
import {
  afterEach,
  beforeAll,
  beforeEach,
  describe,
  expect,
  it,
  vi,
} from "vitest";
import { Attention } from "../core/attention";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE, type UiStorage } from "../core/ui-state";
import { Changes, type ChangeList } from "./changes";
import { ChangesView } from "./changes-view";
import type { GuideFile, GuideResult } from "./guide";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

beforeAll(() => {
  getTestBed().initTestEnvironment(
    BrowserTestingModule,
    platformBrowserTesting(),
  );
});

const KEY = "poimen.guide-viewed";

const LIST: ChangeList = {
  base: "origin/release/next",
  scope: "base",
  from: "abc123",
  files: ["src/a.ts", "z.ts"].map((path) => ({
    path,
    old_path: null,
    status: "modified" as const,
    additions: 1,
    deletions: 0,
    binary: false,
    staged: false,
    conflicted: false,
  })),
};

/** The first step names a file twice and two files that do not exist. */
const GUIDE: GuideFile = {
  version: 1,
  sha: "2222222bbbb",
  source: "write-review-guide",
  summary: "Summary.",
  steps: [
    {
      title: "First",
      text: "t",
      refs: [
        { file: "src/a.ts", line: 1 },
        { file: "docs/new.md" },
        { file: "src/a.ts", line: 9 },
        { file: "constructor" },
      ],
    },
    { title: "Second", text: "t", refs: [{ file: "z.ts" }] },
    { title: "Gone", text: "t", refs: [{ file: "docs/other.md" }] },
  ],
};

const PRINTS = { "src/a.ts": "a1", "z.ts": "z1" };

const ok = (
  fingerprints: Record<string, string> = PRINTS,
  guide = GUIDE,
): GuideResult => ({
  state: "ok",
  head: "1111111aaaa",
  stale: false,
  guide,
  fingerprints,
});

const FIRST = "First\nconstructor\ndocs/new.md\nsrc/a.ts";
const FIRST_PRINTS = { constructor: "", "docs/new.md": "", "src/a.ts": "a1" };
const SECOND = "Second\nz.ts";
const SECOND_PRINTS = { "z.ts": "z1" };

describe("viewed steps of the review guide", () => {
  const panes = signal(new Map());
  let data: Map<string, string>;
  let full: boolean;
  let answer: () => GuideResult | Promise<GuideResult>;
  let fixture: ComponentFixture<ChangesView>;
  let root: HTMLElement;

  const storage: UiStorage = {
    getItem: (k) => data.get(k) ?? null,
    setItem: (k, v) => {
      if (full) throw new Error("QuotaExceededError");
      data.set(k, v);
    },
  };
  const stored = () => JSON.parse(data.get(KEY) ?? "null") as unknown;

  async function until(done: () => boolean): Promise<void> {
    await vi.waitFor(async () => {
      fixture.detectChanges();
      await fixture.whenStable();
      fixture.detectChanges();
      expect(done()).toBe(true);
    });
  }

  /** A start of the app: new stores over the same local storage. */
  function start(): void {
    TestBed.resetTestingModule();
    TestBed.configureTestingModule({
      providers: [
        { provide: UI_STORAGE, useValue: storage },
        { provide: SpacesStore, useValue: { panes } },
        { provide: Attention, useValue: new Attention() },
      ],
    });
  }

  const changes = () => fixture.debugElement.injector.get(Changes);
  const panel = () => root.querySelector("app-guide-panel");
  const marks = () =>
    [
      ...root.querySelectorAll<HTMLButtonElement>(
        "button[aria-pressed].hx-button",
      ),
    ].filter((b) => b.closest("app-guide-panel"));
  const states = () =>
    marks().map(
      (b) => `${b.textContent!.trim()} ${b.getAttribute("aria-pressed")}`,
    );
  const count = () =>
    [...panel()!.querySelectorAll("p")]
      .map((p) => p.textContent!.trim())
      .find((t) => t.endsWith("viewed"));

  async function open(dir = "/repo"): Promise<void> {
    fixture = TestBed.createComponent(ChangesView);
    fixture.componentRef.setInput("dir", dir);
    root = fixture.nativeElement;
    await until(() => !!changes().guideRead());
    changes().listMode.set("guide");
    await until(() => !!panel());
  }

  async function press(step: number): Promise<void> {
    marks()[step].click();
    fixture.detectChanges();
    await fixture.whenStable();
  }

  /** Reads the changes again and waits for the guide's answer to show. */
  async function refresh(next: typeof answer): Promise<void> {
    answer = next;
    const reads = tauri.calls("changes_guide").length;
    await changes().refresh();
    await until(() => tauri.calls("changes_guide").length > reads);
  }

  beforeEach(() => {
    data = new Map();
    full = false;
    answer = () => ok();
    tauri.reset();
    tauri.answer("changes_list", () => structuredClone(LIST));
    tauri.answer("changes_file", () => ({
      state: "text",
      old: "one",
      new: "two",
    }));
    tauri.answer("changes_guide", () => answer());
    start();
  });
  afterEach(() => TestBed.resetTestingModule());

  it("marks a step, counts it and removes the mark with the next press", async () => {
    await open();
    expect(states()).toEqual([
      "Mark viewed false",
      "Mark viewed false",
      "Mark viewed false",
    ]);
    expect(count()).toBe("0 of 3 viewed");

    await press(0);
    expect(states()).toEqual([
      "Viewed true",
      "Mark viewed false",
      "Mark viewed false",
    ]);
    expect(count()).toBe("1 of 3 viewed");
    expect(stored()).toEqual({ "/repo": { [FIRST]: FIRST_PRINTS } });

    await press(0);
    expect(states()[0]).toBe("Mark viewed false");
    expect(count()).toBe("0 of 3 viewed");
    expect(stored()).toEqual({});
  });

  it("gives the button of a step without a diff its own tab stop", async () => {
    await open();
    expect(marks().map((b) => b.tabIndex)).toEqual([-1, -1, 0]);
  });

  it("keeps the marks of a worktree after the tab and the app, and only there", async () => {
    await open();
    await press(1);
    fixture.destroy();
    await open();
    expect(states()[1]).toBe("Viewed true");

    fixture.destroy();
    start();
    await open();
    expect(count()).toBe("1 of 3 viewed");

    fixture.destroy();
    await open("/other");
    expect(count()).toBe("0 of 3 viewed");
    expect(stored()).toEqual({ "/repo": { [SECOND]: SECOND_PRINTS } });
  });

  it.each([
    ["edited", { "src/a.ts": "a2", "z.ts": "z1" }],
    ["created", { "src/a.ts": "a1", "z.ts": "z1", "docs/new.md": "n1" }],
    ["deleted", { "z.ts": "z1" }],
  ])(
    "drops the mark of a step whose file was %s, and no other",
    async (_, prints) => {
      await open();
      await press(0);
      await press(1);
      await refresh(() => ok(prints));
      await until(() => count() === "1 of 3 viewed");
      expect(states().slice(0, 2)).toEqual([
        "Mark viewed false",
        "Viewed true",
      ]);
      expect(stored()).toEqual({ "/repo": { [SECOND]: SECOND_PRINTS } });
    },
  );

  it("keeps the current reference when only a file was edited", async () => {
    await open();
    changes().guideAt.set({ step: 1, ref: 0 });
    await refresh(() => ok({ ...PRINTS, "z.ts": "z2" }));
    expect(changes().guideAt()).toEqual({ step: 1, ref: 0 });
  });

  it("keeps a mark through a rewritten guide while its title and files stay", async () => {
    await open();
    await press(0);
    await press(1);
    await press(2);
    const rewritten: GuideFile = {
      ...GUIDE,
      summary: "Rewritten.",
      steps: [
        { title: "Second, renamed", text: "t", refs: [{ file: "z.ts" }] },
        {
          title: "First",
          text: "other text",
          refs: [
            { file: "constructor" },
            { file: "src/a.ts", line: 3 },
            { file: "docs/new.md" },
          ],
        },
        {
          title: "Gone",
          text: "t",
          refs: [{ file: "docs/other.md" }, { file: "z.ts" }],
        },
      ],
    };
    await refresh(() => ok(PRINTS, rewritten));
    await until(() => count() === "1 of 3 viewed");
    expect(states()).toEqual([
      "Mark viewed false",
      "Viewed true",
      "Mark viewed false",
    ]);
    expect(stored()).toEqual({ "/repo": { [FIRST]: FIRST_PRINTS } });
  });

  it("removes the marks of the directory without a guide file", async () => {
    data.set(KEY, JSON.stringify({ "/other": { [SECOND]: SECOND_PRINTS } }));
    await open();
    await press(0);
    await refresh(() => ({ state: "none" }));
    await until(() => !panel());
    expect(stored()).toEqual({ "/other": { [SECOND]: SECOND_PRINTS } });
  });

  it.each([
    [
      "an invalid file",
      () => ({ state: "invalid", error: "broken" }) as GuideResult,
    ],
    ["a failed read", () => Promise.reject(new Error("boom"))],
  ])("removes no mark for %s", async (_, next) => {
    await open();
    await press(0);
    await refresh(next);
    await until(() => !panel());
    expect(stored()).toEqual({ "/repo": { [FIRST]: FIRST_PRINTS } });
    await refresh(() => ok());
    await until(() => count() === "1 of 3 viewed");
  });

  it.each([
    "{",
    "null",
    "7",
    "[]",
    '{"/repo":[]}',
    '{"/repo":{"Second\\nz.ts":"z1"}}',
    '{"/repo":{"Second\\nz.ts":{"z.ts":1}}}',
  ])(
    "ignores the stored value %s and replaces it with the next mark",
    async (value) => {
      data.set(KEY, value);
      await open();
      expect(count()).toBe("0 of 3 viewed");
      expect(data.get(KEY)).toBe(value);
      await press(1);
      expect(stored()).toEqual({ "/repo": { [SECOND]: SECOND_PRINTS } });
    },
  );

  it("keeps the marks for the session when the storage is full", async () => {
    full = true;
    await open();
    await press(1);
    expect(count()).toBe("1 of 3 viewed");
    fixture.destroy();
    await open();
    expect(states()[1]).toBe("Viewed true");
    expect(data.has(KEY)).toBe(false);
  });
});
