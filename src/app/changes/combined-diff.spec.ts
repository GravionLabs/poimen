// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { Attention } from "../core/attention";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE, type UiStorage } from "../core/ui-state";
import { signal } from "@angular/core";
import { Changes, type ChangedFile, type FileContent } from "./changes";
import { CombinedDiff, estimateHeight } from "./combined-diff";
import { LineComments } from "./line-comments";
import { DiffEditor } from "./diff-editor";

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

function file(path: string, extra: Partial<ChangedFile> = {}): ChangedFile {
  return {
    path,
    old_path: null,
    status: "modified",
    additions: 1,
    deletions: 1,
    binary: false,
    staged: false,
    ...extra,
  } as ChangedFile;
}

const FILES = [file("a.ts"), file("b.ts"), file("c.bin", { binary: true }), file("d.ts")];
const CONTENT: Record<string, FileContent> = {
  "a.ts": { state: "text", old: "one\n", new: "two\n" },
  "b.ts": { state: "text", old: "x\n", new: "y\n" },
  "c.bin": { state: "binary" },
  "d.ts": { state: "large", additions: 9000, deletions: 1 },
};

class FakeObserver {
  static all: FakeObserver[] = [];
  readonly targets = new Set<Element>();
  constructor(
    private readonly callback: IntersectionObserverCallback,
    options?: IntersectionObserverInit,
  ) {
    // CodeMirror makes observers too; only the one of the list (it has a margin) counts.
    if (options?.rootMargin) FakeObserver.all.push(this);
  }
  observe(el: Element) {
    this.targets.add(el);
  }
  unobserve(el: Element) {
    this.targets.delete(el);
  }
  disconnect() {
    this.targets.clear();
  }
  /** Reports the sections of these paths as the ones near the viewport. */
  show(...paths: string[]) {
    const entries = [...this.targets].map((target) => ({
      target,
      isIntersecting: paths.includes((target as HTMLElement).dataset["path"] ?? ""),
    }));
    this.callback(entries as IntersectionObserverEntry[], this as unknown as IntersectionObserver);
  }
}

function memory(): UiStorage {
  const data = new Map<string, string>();
  return { getItem: (k) => data.get(k) ?? null, setItem: (k, v) => void data.set(k, v) };
}

async function settle(f: { detectChanges(): void; whenStable(): Promise<unknown> }) {
  for (let i = 0; i < 6; i++) {
    await new Promise<void>((r) => queueMicrotask(r));
    await new Promise((r) => requestAnimationFrame(r));
    f.detectChanges();
    await f.whenStable();
  }
}

async function render(selected?: string) {
  tauri.answer("changes_file", (args) => CONTENT[args?.["path"] as string]);
  TestBed.configureTestingModule({
    providers: [
      { provide: UI_STORAGE, useValue: memory() },
      { provide: SpacesStore, useValue: { panes: signal(new Map()) } },
      { provide: Attention, useValue: new Attention() },
      Changes,
      LineComments,
    ],
  });
  const changes = TestBed.inject(Changes);
  changes.dir.set("/repo");
  const lineComments = TestBed.inject(LineComments);
  lineComments.follow("/repo");
  const f = TestBed.createComponent(CombinedDiff);
  f.componentRef.setInput("list", FILES);
  if (selected) f.componentRef.setInput("selected", selected);
  f.detectChanges();
  await settle(f);
  return { f, changes, lineComments, root: f.nativeElement as HTMLElement };
}

const observer = () => FakeObserver.all[FakeObserver.all.length - 1]!;
const section = (root: HTMLElement, path: string) =>
  root.querySelector<HTMLElement>(`[data-path="${path}"]`)!;

beforeEach(() => {
  tauri.reset();
  FakeObserver.all = [];
  vi.stubGlobal("IntersectionObserver", FakeObserver);
});
afterEach(() => {
  TestBed.resetTestingModule();
  vi.unstubAllGlobals();
});

describe("CombinedDiff", () => {
  it("mounts and reads only the sections near the viewport", async () => {
    const { f, root } = await render();
    expect(root.querySelectorAll(".section")).toHaveLength(4);
    expect(root.querySelector(".cm-editor")).toBeNull();
    expect(tauri.calls("changes_file")).toEqual([]);

    observer().show("a.ts");
    await settle(f);
    expect(section(root, "a.ts").querySelector(".cm-editor")).not.toBeNull();
    expect(section(root, "b.ts").querySelector(".cm-editor")).toBeNull();
    expect(tauri.calls("changes_file")).toHaveLength(1);

    observer().show("b.ts");
    await settle(f);
    expect(section(root, "a.ts").querySelector(".cm-editor")).toBeNull();
    expect(section(root, "b.ts").querySelector(".cm-editor")).not.toBeNull();
    // The header stays, and the unmounted section keeps a height.
    expect(section(root, "a.ts").querySelector(".head")).not.toBeNull();
    expect(section(root, "a.ts").style.minHeight).toBe(`${estimateHeight(FILES[0]!)}px`);
  });

  it("keeps the height a section had when it was unmounted", async () => {
    const { f, root } = await render();
    observer().show("a.ts");
    await settle(f);
    Object.defineProperty(section(root, "a.ts"), "offsetHeight", { value: 321 });
    observer().show("b.ts");
    await settle(f);
    expect(section(root, "a.ts").style.minHeight).toBe("321px");
  });

  it("gives a mounted section with its diff its real height, not the estimate", async () => {
    const { f, root } = await render();
    expect(section(root, "a.ts").style.minHeight).toBe(`${estimateHeight(FILES[0]!)}px`);
    observer().show("a.ts");
    await settle(f);
    expect(section(root, "a.ts").querySelector(".cm-editor")).not.toBeNull();
    expect(section(root, "a.ts").style.minHeight).toBe("");
  });

  it("shows the notices of binary and large files, and loads a large diff on request", async () => {
    const { f, root } = await render();
    observer().show("c.bin", "d.ts");
    await settle(f);
    expect(section(root, "c.bin").textContent).toContain("Binary file");
    expect(section(root, "d.ts").textContent).toContain("Large diff, not shown");
    CONTENT["d.ts"] = { state: "text", old: "p\n", new: "q\n" };
    section(root, "d.ts").querySelector<HTMLButtonElement>(".large button")!.click();
    await settle(f);
    expect(tauri.calls("changes_file").at(-1)).toMatchObject({ path: "d.ts", force: true });
    expect(section(root, "d.ts").querySelector(".cm-editor")).not.toBeNull();
    CONTENT["d.ts"] = { state: "large", additions: 9000, deletions: 1 };
  });

  it("collapses a section", async () => {
    const { f, root } = await render();
    observer().show("a.ts");
    await settle(f);
    section(root, "a.ts").querySelector<HTMLButtonElement>(".toggle")!.click();
    await settle(f);
    expect(section(root, "a.ts").querySelector(".cm-editor")).toBeNull();
    expect(section(root, "a.ts").querySelector(".head")).not.toBeNull();
  });

  it("scrolls to the selected file and follows the file in view", async () => {
    const { f, root } = await render();
    const scroller = root.querySelector<HTMLElement>(".scroll")!;
    FILES.forEach((file, i) => {
      const el = section(root, file.path);
      Object.defineProperty(el, "offsetTop", { value: i * 100 });
      Object.defineProperty(el, "offsetHeight", { value: 100 });
    });
    const seen: string[] = [];
    f.componentInstance.inView.subscribe((p) => seen.push(p));

    f.componentRef.setInput("selected", "b.ts");
    f.detectChanges();
    await settle(f);
    expect(scroller.scrollTop).toBe(100);
    // The scroll event of the jump does not report another file.
    scroller.dispatchEvent(new Event("scroll"));
    expect(seen).toEqual([]);

    scroller.scrollTop = 250;
    scroller.dispatchEvent(new Event("scroll"));
    expect(seen).toEqual(["c.bin"]);
    // The follow does not scroll again.
    f.componentRef.setInput("selected", "c.bin");
    f.detectChanges();
    await settle(f);
    expect(scroller.scrollTop).toBe(250);
  });

  it("scrolls to the file selected before it mounted, and again to the selected file on request", async () => {
    // Sections 100 px apart, already at the first render.
    vi.spyOn(HTMLElement.prototype, "offsetTop", "get").mockImplementation(function (
      this: HTMLElement,
    ) {
      const index = FILES.findIndex((file) => file.path === this.dataset["path"]);
      return Math.max(0, index) * 100;
    });
    const { f, root } = await render("d.ts");
    const scroller = root.querySelector<HTMLElement>(".scroll")!;
    expect(scroller.scrollTop).toBe(300);

    // The user scrolls away; choosing the selected file again scrolls back to it.
    scroller.scrollTop = 0;
    f.componentInstance.scrollTo("d.ts");
    expect(scroller.scrollTop).toBe(300);
    vi.restoreAllMocks();
  });

  it("hands a comment of the second section to the pending list of the tab", async () => {
    const { f, lineComments } = await render();
    observer().show("a.ts", "b.ts");
    await settle(f);
    const editors = f.debugElement.queryAll((d) => d.componentInstance instanceof DiffEditor);
    expect(editors).toHaveLength(2);
    (editors[1]!.componentInstance as DiffEditor).commentAdded.emit({
      path: "b.ts",
      side: "new",
      start: 1,
      end: 1,
      quote: "y",
      text: "rename",
    });
    expect(lineComments.pending().map((c) => c.path)).toEqual(["b.ts"]);
    expect(lineComments.forFile("b.ts")).toHaveLength(1);
  });
});
