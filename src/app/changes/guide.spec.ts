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
import { Changes, type ChangeList, type ChangedFile } from "./changes";
import { ChangesDrafts } from "./changes-drafts";
import { ChangesView } from "./changes-view";
import {
  Guide,
  refLocation,
  unnamedFiles,
  type GuideFile,
  type GuideResult,
} from "./guide";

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

function file(path: string, cls: ChangedFile["class"] = "source"): ChangedFile {
  return {
    path,
    old_path: null,
    status: "modified",
    additions: 1,
    deletions: 0,
    binary: false,
    staged: false,
    conflicted: false,
    class: cls,
  };
}

const LIST: ChangeList = {
  base: "origin/release/next",
  scope: "base",
  from: "abc123",
  files: [
    file("z.ts"),
    file("src/a.ts"),
    file("src/b.ts"),
    file("src/c.spec.ts", "tests"),
  ],
};

const GUIDE: GuideFile = {
  version: 1,
  sha: "2222222bbbb",
  source: "write-review-guide",
  summary: "Adds <b>x</b>, see https://example.com",
  steps: [
    {
      title: "First <b>x</b>",
      text: "Line one <b>x</b>\nhttps://example.com",
      refs: [
        { file: "docs/gone.md" },
        { file: "src/b.ts", line: 12 },
        { file: "src/a.ts", line: 12, endLine: 40 },
      ],
    },
    {
      title: "Unreachable",
      text: "Still shown.",
      refs: [{ file: "docs/other.md" }],
    },
  ],
};

const ok = (guide = GUIDE, stale = false): GuideResult => ({
  state: "ok",
  head: "1111111aaaa",
  stale,
  guide,
});

describe("guide helpers", () => {
  it("writes a reference as file, line or range", () => {
    expect(refLocation({ file: "a.ts" })).toBe("a.ts");
    expect(refLocation({ file: "a.ts", line: 12 })).toBe("a.ts:12");
    expect(refLocation({ file: "a.ts", line: 12, endLine: 12 })).toBe(
      "a.ts:12",
    );
    expect(refLocation({ file: "a.ts", line: 12, endLine: 40 })).toBe(
      "a.ts:12-40",
    );
  });

  it("lists the files no reference names, in list order", () => {
    expect(unnamedFiles(LIST.files, GUIDE).map((f) => f.path)).toEqual([
      "z.ts",
      "src/c.spec.ts",
    ]);
  });
});

describe("review guide in the Changes tab", () => {
  const panes = signal(new Map());
  let answer: () => GuideResult | Promise<GuideResult> | undefined;
  let fixture: ComponentFixture<ChangesView>;
  let root: HTMLElement;

  const storage: UiStorage = { getItem: () => null, setItem: () => undefined };

  /** Renders until the condition holds (reads answer in microtasks, `@defer` loads a chunk). */
  async function until(done: () => boolean): Promise<void> {
    await vi.waitFor(async () => {
      fixture.detectChanges();
      await fixture.whenStable();
      fixture.detectChanges();
      expect(done()).toBe(true);
    });
  }

  /** The text of a row, its parts separated by a space. */
  const label = (b: Element) =>
    [...b.children]
      .map((part) => part.textContent!.replace(/\s+/g, " ").trim())
      .join(" ")
      .trim() || b.textContent!.trim();
  const button = (
    name: string,
    within: Element = root,
  ): HTMLButtonElement | undefined =>
    [...within.querySelectorAll("button")].find((b) => label(b) === name);
  const list = (name: string) =>
    root.querySelector(`hx-list[aria-label="${name}"]`);
  const fileList = () =>
    root.querySelector('[role="listbox"][aria-label="Changed files"]');
  const switcher = () => root.querySelector('[aria-label="List"]');
  const notes = () =>
    [...root.querySelectorAll('p[role="status"]')].map((p) =>
      p.textContent!.trim(),
    );
  const changes = () => fixture.debugElement.injector.get(Changes);
  const guideRead = () => tauri.calls("changes_guide").length;

  function create(): void {
    fixture = TestBed.createComponent(ChangesView);
    fixture.componentRef.setInput("dir", "/repo");
    root = fixture.nativeElement;
  }

  async function render(result: typeof answer): Promise<void> {
    answer = result;
    create();
    await until(
      () => !!fileList() && guideRead() > 0 && !!changes().guideRead(),
    );
  }

  async function openGuide(): Promise<void> {
    button("Guide", switcher()!)!.click();
    await until(() => !!list("Review guide"));
  }

  beforeEach(() => {
    tauri.reset();
    tauri.answer("changes_list", () => structuredClone(LIST));
    tauri.answer("changes_file", () => ({
      state: "text",
      old: "one",
      new: "two",
    }));
    tauri.answer("changes_guide", () => answer());
    TestBed.configureTestingModule({
      providers: [
        { provide: UI_STORAGE, useValue: storage },
        { provide: SpacesStore, useValue: { panes } },
        { provide: Attention, useValue: new Attention() },
      ],
    });
  });
  afterEach(() => TestBed.resetTestingModule());

  it("reads the guide with every read of the changes", async () => {
    await render(() => ok());
    expect(tauri.calls("changes_guide")).toEqual([{ dir: "/repo" }]);
    await changes().refresh();
    await until(() => guideRead() === 2);
  });

  it("offers Files and Guide, starting with the files", async () => {
    await render(() => ok());
    expect(button("Files", switcher()!)!.getAttribute("aria-pressed")).toBe(
      "true",
    );
    expect(list("Review guide")).toBeNull();
    await openGuide();
    expect(fileList()).toBeNull();
    button("Files", switcher()!)!.click();
    await until(() => !!fileList());
  });

  it("keeps the choice per directory", async () => {
    await render(() => ok());
    await openGuide();
    fixture.destroy();
    create();
    await until(() => !!list("Review guide"));
    expect(TestBed.inject(ChangesDrafts).for("/other").list()).toBe("files");
  });

  it.each([
    ["no file", () => ({ state: "none" }) as GuideResult],
    ["no answer", () => undefined],
  ])("shows the file list without a switch: %s", async (_, result) => {
    answer = result;
    create();
    await until(() => !!fileList() && !!changes().guideRead());
    expect(switcher()).toBeNull();
    expect(notes()).toEqual([]);
  });

  it("notes an invalid file and leaves the list and diff working", async () => {
    await render(() => ({
      state: "invalid",
      error: "steps: must not be empty",
    }));
    expect(notes()).toEqual([
      "The guide file is not valid and is ignored: steps: must not be empty",
    ]);
    expect(switcher()).toBeNull();
    await until(() => !!root.querySelector(".cm-mergeView"));
  });

  it("counts a failed call as an invalid file", async () => {
    await render(() => Promise.reject(new Error("boom")));
    expect(notes()[0]).toBe(
      "The guide file is not valid and is ignored: Error: boom",
    );
    expect(changes().error()).toBeNull();
    expect(switcher()).toBeNull();
  });

  it("notes a stale guide and still offers it", async () => {
    await render(() => ok(GUIDE, true));
    expect(notes()).toEqual([
      "This guide is for 2222222, but HEAD is 1111111.",
    ]);
    await openGuide();
  });

  it("shows summary, source, numbered steps and references as written", async () => {
    await render(() => ok());
    await openGuide();
    const panel = root.querySelector("app-guide-panel")!;
    expect(panel.textContent).toContain(GUIDE.summary);
    expect(panel.textContent).toContain("write-review-guide");
    expect(panel.querySelector("b")).toBeNull();
    expect(panel.querySelector("a")).toBeNull();
    const text = [...panel.querySelectorAll("p")].find((p) =>
      p.textContent!.startsWith("Line one"),
    )!;
    expect(text.textContent).toBe(GUIDE.steps[0].text);
    expect(getComputedStyle(text).whiteSpace).toBe("pre-wrap");
    const rows = [
      ...list("Review guide")!.querySelectorAll("button[hx-list-row]"),
    ].map(label);
    expect(rows).toEqual([
      "1. First <b>x</b>",
      "docs/gone.md not changed",
      "src/b.ts:12",
      "src/a.ts:12-40",
      "2. Unreachable",
      "docs/other.md not changed",
    ]);
  });

  it("disables what has no diff and keeps its text", async () => {
    await render(() => ok());
    await openGuide();
    expect(button("docs/gone.md not changed")!.disabled).toBe(true);
    expect(button("src/b.ts:12")!.disabled).toBe(false);
    expect(button("2. Unreachable")!.disabled).toBe(true);
    expect(root.textContent).toContain("Still shown.");
  });

  it("opens the diff of a reference and marks it as current", async () => {
    await render(() => ok());
    await openGuide();
    button("src/a.ts:12-40")!.click();
    await until(
      () => button("src/a.ts:12-40")!.getAttribute("aria-current") === "true",
    );
    expect(changes().selected()).toBe("src/a.ts");
    expect(tauri.calls("changes_file").at(-1)).toMatchObject({
      path: "src/a.ts",
    });
    expect(button("src/b.ts:12")!.hasAttribute("aria-current")).toBe(false);
  });

  it("opens the first reference with a diff on a click on a step", async () => {
    await render(() => ok());
    await openGuide();
    button("1. First <b>x</b>")!.click();
    await until(
      () => button("src/b.ts:12")!.getAttribute("aria-current") === "true",
    );
    expect(changes().selected()).toBe("src/b.ts");
  });

  it("lists the files outside the guide, whatever the class filter, and opens them", async () => {
    await render(() => ok());
    changes().classFilter.set("tests");
    await openGuide();
    const names = () =>
      [...list("Not in the guide")!.querySelectorAll("button")].map(label);
    expect(names()).toEqual(["M z.ts", "M c.spec.ts src/"]);
    button("M z.ts")!.click();
    await until(() => changes().selected() === "z.ts");
    expect(changes().classFilter()).toBe("tests");
  });

  it("treats a file the class filter hides as any other open file", async () => {
    const list: ChangeList = {
      ...LIST,
      files: [{ ...file("z.ts"), conflicted: true }, ...LIST.files.slice(1)],
    };
    tauri.answer("changes_list", () => structuredClone(list));
    tauri.answer("changes_findings", () => ({
      state: "ok",
      head: "1111111aaaa",
      stale: false,
      findings: {
        version: 1,
        sha: "1111111aaaa",
        source: "review",
        findings: [
          { severity: "major", file: "z.ts", line: 1, title: "t", why: "w" },
        ],
      },
    }));
    await render(() => ok());
    changes().classFilter.set("tests");
    await openGuide();
    button("M z.ts")!.click();
    await until(() => !!root.querySelector("app-conflict-view .stage-file"));
    expect(root.querySelector("app-findings-panel")).toBeNull();
    root
      .querySelector<HTMLButtonElement>("app-conflict-view .stage-file")!
      .click();
    await until(() => tauri.calls("changes_stage").length === 1);
    expect(tauri.calls("changes_stage")).toEqual([
      { dir: "/repo", paths: ["z.ts"], stage: true },
    ]);
  });

  it("keeps the guide when the class filter leaves no file", async () => {
    await render(() => ok());
    await openGuide();
    changes().classFilter.set("generated");
    await until(() => changes().files().length === 0);
    expect(list("Review guide")).not.toBeNull();
  });

  it("scrolls to the section in All files, also for a file the filter hides", async () => {
    await render(() => ok());
    button("All files")!.click();
    changes().classFilter.set("tests");
    await openGuide();
    const scroll = vi.spyOn(
      (await import("./combined-diff")).CombinedDiff.prototype,
      "scrollTo",
    );
    button("src/a.ts:12-40")!.click();
    await until(() => !!root.querySelector('[data-path="src/a.ts"]'));
    expect(changes().classFilter()).toBeNull();
    expect(scroll).toHaveBeenCalledWith("src/a.ts");
    scroll.mockRestore();
  });

  it("leaves Not in the guide out when every file is named", async () => {
    const all: GuideFile = {
      ...GUIDE,
      steps: [
        {
          title: "All",
          text: "t",
          refs: LIST.files.map((f) => ({ file: f.path })),
        },
      ],
    };
    await render(() => ok(all));
    await openGuide();
    expect(list("Not in the guide")).toBeNull();
    expect(root.textContent).not.toContain("Not in the guide");
  });

  it("forgets the current reference when the guide changes, not when it is read again", async () => {
    let guide = GUIDE;
    await render(() => ok(guide));
    await openGuide();
    button("src/b.ts:12")!.click();
    await changes().refresh();
    await until(() => guideRead() === 2 && !!list("Review guide"));
    expect(changes().guideAt()).toEqual({ step: 0, ref: 1 });
    guide = { ...GUIDE, summary: "New." };
    await changes().refresh();
    await until(() => root.textContent!.includes("New."));
    expect(changes().guideAt()).toBeNull();
    expect(button("src/b.ts:12")!.hasAttribute("aria-current")).toBe(false);
  });

  it("drops the answer of an older read", async () => {
    const answers: ((r: GuideResult) => void)[] = [];
    answer = () => new Promise<GuideResult>((resolve) => answers.push(resolve));
    create();
    await until(() => answers.length === 1);
    const store = fixture.debugElement.injector.get(Guide);
    const second = store.refresh();
    answers[1](ok({ ...GUIDE, summary: "Newer." }));
    await second;
    answers[0](ok({ ...GUIDE, summary: "Older." }));
    await until(() => store.file() !== null);
    expect(store.file()!.summary).toBe("Newer.");
  });
});
