// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed, type ComponentFixture } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { tauri } from "../core/tauri.mock";
import { QUICK_OPEN_LIMIT, QuickOpen, pathPositions } from "./quick-open";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});
Element.prototype.scrollIntoView = () => undefined;

/** The answers of `fs_search` by query. */
let results: Record<string, string[]>;

beforeEach(() => {
  TestBed.resetTestingModule();
  tauri.reset();
  results = {
    "": ["README.md", "src/main.rs", "src/lib.rs"],
    main: ["src/main.rs", "docs/domain.md"],
  };
  tauri.answer("fs_search", (a) => results[a!["query"] as string] ?? []);
  // JIT in vitest does not load template files: give the real template inline.
  TestBed.overrideComponent(QuickOpen, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/pane-editor/quick-open.html", "utf8"),
    },
  });
});

async function settle(fixture: ComponentFixture<unknown>) {
  for (let i = 0; i < 4; i++) {
    fixture.detectChanges();
    await new Promise<void>((r) => queueMicrotask(r));
    await fixture.whenStable();
  }
  fixture.detectChanges();
}

async function render() {
  const fixture = TestBed.createComponent(QuickOpen);
  const picked: string[] = [];
  let closed = 0;
  fixture.componentInstance.picked.subscribe((p) => picked.push(p));
  fixture.componentInstance.closed.subscribe(() => closed++);
  fixture.componentRef.setInput("root", "/work/alpha");
  const el = fixture.nativeElement as HTMLElement;
  document.body.appendChild(el);
  await settle(fixture);
  const input = el.querySelector("input")!;
  const rows = () => [...el.querySelectorAll<HTMLElement>('[role="option"]')];
  const paths = () => rows().map((r) => r.textContent!.replace(/\s+/g, ""));
  const marked = (row: number) =>
    [...rows()[row].querySelectorAll("mark")].map((m) => m.textContent);
  const type = async (value: string) => {
    input.value = value;
    input.dispatchEvent(new Event("input"));
    await settle(fixture);
  };
  const press = async (key: string) => {
    const event = new KeyboardEvent("keydown", {
      key,
      bubbles: true,
      cancelable: true,
    });
    input.dispatchEvent(event);
    await settle(fixture);
    return event;
  };
  return {
    fixture,
    el,
    input,
    rows,
    paths,
    marked,
    type,
    press,
    picked,
    closed: () => closed,
  };
}

describe("pathPositions", () => {
  it("marks the match in the file name before one in the directories", () => {
    expect(pathPositions("ab", "ab/cab.ts")).toEqual([4, 5]);
  });

  it("marks across the path when the name does not match, with either separator", () => {
    expect(pathPositions("sm", "src/main.rs")).toEqual([0, 4]);
    expect(pathPositions("c\\m", "src/main.rs")).toEqual([2, 3, 4]);
  });

  it("marks nothing for an empty query or no match", () => {
    expect(pathPositions("", "a.ts")).toEqual([]);
    expect(pathPositions("zz", "a.ts")).toEqual([]);
  });
});

describe("QuickOpen", () => {
  it("lists the files of the root through fs_search and takes the focus", async () => {
    const view = await render();
    expect(view.paths()).toEqual(["README.md", "src/main.rs", "src/lib.rs"]);
    expect(document.activeElement).toBe(view.input);
    expect(tauri.calls("fs_search")).toEqual([
      { root: "/work/alpha", query: "", limit: QUICK_OPEN_LIMIT },
    ]);
  });

  it("filters while typing and highlights the matched characters", async () => {
    const view = await render();
    await view.type("main");
    expect(view.paths()).toEqual(["src/main.rs", "docs/domain.md"]);
    expect(view.marked(0)).toEqual(["main"]);
    expect(view.marked(1)).toEqual(["main"]);
  });

  it("says when nothing matches and picks nothing on Enter", async () => {
    const view = await render();
    await view.type("zzz");
    expect(view.rows()).toEqual([]);
    expect(view.el.textContent).toContain("No matching files");
    await view.press("Enter");
    expect(view.picked).toEqual([]);
  });

  it("shows why the search failed", async () => {
    tauri.answer("fs_search", () => {
      throw "The root is not allowed";
    });
    const view = await render();
    expect(view.el.textContent).toContain("The root is not allowed");
    expect(view.el.textContent).not.toContain("No matching files");
  });

  it("picks the selected file with Enter as a path below the root", async () => {
    const view = await render();
    await view.press("ArrowDown");
    await view.press("Enter");
    expect(view.picked).toEqual(["/work/alpha/src/main.rs"]);
  });

  it("wraps with the arrows and picks a clicked row", async () => {
    const view = await render();
    await view.press("ArrowUp");
    expect(view.rows().map((r) => r.getAttribute("aria-selected"))).toEqual([
      "false",
      "false",
      "true",
    ]);
    view.rows()[0].click();
    expect(view.picked).toEqual(["/work/alpha/README.md"]);
  });

  it("closes with Escape, which goes no further, and with the backdrop", async () => {
    const view = await render();
    const outside = vi.fn();
    document.body.addEventListener("keydown", outside);
    const event = await view.press("Escape");
    document.body.removeEventListener("keydown", outside);
    expect(view.closed()).toBe(1);
    expect(event.defaultPrevented).toBe(true);
    expect(outside).not.toHaveBeenCalled();
    view.el.querySelector<HTMLElement>(".backdrop")!.click();
    expect(view.closed()).toBe(2);
  });

  it("searches one query at a time, ends on the latest and ignores Enter until then", async () => {
    const view = await render();
    let answer!: (paths: string[]) => void;
    tauri.answer("fs_search", () => new Promise<string[]>((resolve) => (answer = resolve)));
    await view.type("m");
    await view.type("ma");
    await view.type("main");
    await view.press("Enter");
    expect(view.picked).toEqual([]);
    expect(tauri.calls("fs_search").map((c) => c!["query"])).toEqual(["", "m"]);
    answer(["m.txt"]);
    await settle(view.fixture);
    expect(tauri.calls("fs_search").map((c) => c!["query"])).toEqual(["", "m", "main"]);
    answer(["src/main.rs"]);
    await settle(view.fixture);
    await view.press("Enter");
    expect(view.picked).toEqual(["/work/alpha/src/main.rs"]);
  });
});
