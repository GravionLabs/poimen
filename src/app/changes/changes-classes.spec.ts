// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { Attention } from "../core/attention";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE, type UiStorage } from "../core/ui-state";
import { CLASS_RULES, classTotals, type ChangedFile, type FileClass } from "./changes";
import { ChangesView } from "./changes-view";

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

function file(path: string, cls: FileClass, additions: number, deletions: number): ChangedFile {
  return {
    path,
    old_path: null,
    status: "modified",
    additions,
    deletions,
    binary: false,
    staged: false,
    conflicted: false,
    class: cls,
  };
}

const FILES = [
  file("src/a.ts", "source", 3, 1),
  file("src/a.spec.ts", "tests", 5, 0),
  file("pnpm-lock.yaml", "generated", 9, 9),
];

async function render(files: ChangedFile[] = FILES, scope = "base") {
  tauri.answer("changes_list", () => ({
    base: "origin/x",
    scope,
    from: "abc",
    files,
  }));
  tauri.answer("changes_file", () => ({ state: "binary" }));
  const storage: UiStorage = { getItem: () => null, setItem: () => undefined };
  TestBed.configureTestingModule({
    providers: [
      { provide: UI_STORAGE, useValue: storage },
      { provide: SpacesStore, useValue: { panes: signal(new Map()) } },
      { provide: Attention, useValue: new Attention() },
    ],
  });
  const fixture = TestBed.createComponent(ChangesView);
  fixture.componentRef.setInput("dir", "/repo");
  for (let i = 0; i < 3; i++) {
    fixture.detectChanges();
    await fixture.whenStable();
  }
  fixture.detectChanges();
  return fixture;
}

beforeEach(() => tauri.reset());
afterEach(() => TestBed.resetTestingModule());

describe("line counts by class (#1324)", () => {
  it("sums per class, a file without a class counts as source", () => {
    const old = { ...file("x", "source", 2, 2), class: undefined };
    expect(classTotals([...FILES, old]).source).toEqual({
      additions: 5,
      deletions: 3,
      files: 2,
    });
    expect(classTotals(FILES).generated).toEqual({
      additions: 9,
      deletions: 9,
      files: 1,
    });
  });

  it("shows the counts per class with the rule as a tooltip and filters the list", async () => {
    const f = await render();
    const root: HTMLElement = f.nativeElement;
    const chip = (c: string) =>
      [...root.querySelectorAll<HTMLElement>(".class")].find((b) => b.textContent!.includes(c))!;
    const text = (c: string) => chip(c).textContent!.replace(/\s+/g, "");
    expect([text("source"), text("tests"), text("generated")]).toEqual([
      "source+3−1",
      "tests+5−0",
      "generated+9−9",
    ]);
    expect(CLASS_RULES.generated).toContain("linguist-generated");
    expect(CLASS_RULES.tests).toContain("*.spec.*");
    expect(chip("generated").hasAttribute("title")).toBe(false);
    const listed = () =>
      [...root.querySelectorAll(".file")].map((n) => n.getAttribute("data-path"));
    const marked = () => [...root.querySelectorAll(".class.app-filter-set")];
    expect(marked()).toEqual([]);
    chip("generated").click();
    f.detectChanges();
    expect(marked()).toEqual([chip("generated")]);
    expect(chip("generated").getAttribute("aria-pressed")).toBe("true");
    expect(listed()).toEqual(["pnpm-lock.yaml"]);
    expect(root.querySelector("header .totals .add")!.textContent).toBe("+17");
    chip("generated").click();
    f.detectChanges();
    expect(listed()).toHaveLength(3);
    expect(marked()).toEqual([]);
  });

  it("counts staged files of every class and words an empty class", async () => {
    const f = await render([{ ...file("src/a.ts", "source", 3, 1), staged: true }], "uncommitted");
    const root: HTMLElement = f.nativeElement;
    [...root.querySelectorAll("button")]
      .find((b) => b.textContent!.trim() === "Uncommitted")!
      .click();
    for (let i = 0; i < 3; i++) {
      await f.whenStable();
      f.detectChanges();
    }
    const chip = [...root.querySelectorAll<HTMLElement>(".class")].find((b) =>
      b.textContent!.includes("generated"),
    )!;
    chip.click();
    await f.whenStable();
    f.detectChanges();
    expect(root.querySelector(".commit")!.textContent!.replace(/\s+/g, "")).toBe("Commit(1)");
    expect(root.querySelector(".empty")!.textContent).toContain("No generated files changed");
  });
});
