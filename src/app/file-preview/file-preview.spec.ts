// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { EditorView } from "@codemirror/view";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { tauri } from "../core/tauri.mock";
import { renderDiagrams } from "../github/markdown-diagrams";
import { FilePreview } from "./file-preview";
import type { FilePreviewData } from "./preview-model";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("../github/markdown-diagrams", () => ({ renderDiagrams: vi.fn() }));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

beforeEach(() => {
  tauri.reset();
  vi.mocked(renderDiagrams).mockClear();
  TestBed.resetTestingModule();
});

async function render(path: string, data: FilePreviewData | Error) {
  tauri.answer("preview_read", () => {
    if (data instanceof Error) throw data;
    return data;
  });
  const fixture = TestBed.createComponent(FilePreview);
  fixture.componentRef.setInput("path", path);
  await settle(fixture);
  return fixture;
}

async function settle(f: { detectChanges(): void; whenStable(): Promise<unknown> }) {
  for (let i = 0; i < 3; i++) {
    f.detectChanges();
    await new Promise<void>((r) => queueMicrotask(r));
    await f.whenStable();
  }
  f.detectChanges();
}

/** The text of the source view once it is there (the view and its language load lazily). */
async function source(f: { detectChanges(): void; nativeElement: HTMLElement }) {
  return vi.waitFor(() => {
    f.detectChanges();
    const content = f.nativeElement.querySelector(".cm-content");
    if (!content) throw new Error("no source view yet");
    return content;
  });
}

const root = (f: { nativeElement: HTMLElement }) => f.nativeElement;
const text = (data: string): FilePreviewData => ({
  state: "text",
  text: data,
  size: data.length,
  hash: `hash of ${data}`,
});
/** A button by its accessible name: the `aria-label` of an icon-only button, else its text. */
const button = (f: { nativeElement: HTMLElement }, label: string) =>
  [...root(f).querySelectorAll("button")].find(
    (b) => (b.getAttribute("aria-label") ?? b.textContent!.trim()) === label,
  );

describe("FilePreview", () => {
  it("renders Markdown through the sanitizing renderer", async () => {
    const f = await render(
      "/r/PLAN.md",
      text("# Plan\n\n<script>alert(1)</script>\n\n[x](javascript:alert(1)) **bold**"),
    );
    const html = root(f).querySelector('[data-testid="rendered"]')!;
    expect(html.querySelector("h1")?.textContent).toBe("Plan");
    expect(html.querySelector("strong")?.textContent).toBe("bold");
    expect(html.querySelector("script")).toBeNull();
    expect(html.innerHTML).not.toContain("javascript:");
    expect(tauri.calls("preview_read")).toEqual([{ path: "/r/PLAN.md" }]);
  });

  it("renders the diagrams of the rendered text, again when the theme changes", async () => {
    const f = await render("/r/PLAN.md", text("```mermaid\ngraph TD\n```"));
    const diagrams = vi.mocked(renderDiagrams);
    const rendered = root(f).querySelector('[data-testid="rendered"]');
    expect(diagrams).toHaveBeenLastCalledWith(rendered);
    diagrams.mockClear();
    document.documentElement.classList.add("app-dark");
    await vi.waitFor(() => expect(diagrams).toHaveBeenCalledWith(rendered));
    document.documentElement.classList.remove("app-dark");
    f.componentInstance["view"].set("source");
    await settle(f);
    diagrams.mockClear();
    document.documentElement.classList.add("app-dark");
    await settle(f);
    expect(diagrams).not.toHaveBeenCalled();
    document.documentElement.classList.remove("app-dark");
  });

  it("toggles between the rendered text and the source", async () => {
    const f = await render("/r/PLAN.md", text("# Plan"));
    expect(root(f).querySelector("app-source-view")).toBeNull();
    f.componentInstance["view"].set("source");
    await settle(f);
    expect(root(f).querySelector('[data-testid="rendered"]')).toBeNull();
    expect((await source(f)).textContent).toBe("# Plan");
  });

  it.each([
    ["/r/a.csv", 'name,note\nada,"a, b"\n'],
    ["/r/a.tsv", "name\tnote\nada\ta, b\n"],
  ])("shows %s as a table and toggles to the source", async (path, data) => {
    const f = await render(path, text(data));
    const cells = (selector: string) =>
      [...root(f).querySelectorAll(selector)].map((cell) => cell.textContent!.trim());
    expect(cells('th[scope="col"]')).toEqual(["name", "note"]);
    expect(cells("tbody td")).toEqual(["ada", "a, b"]);
    expect(root(f).querySelector("table")!.classList).toContain("hx-table-sticky");
    expect([...root(f).querySelectorAll("col")].map((col) => col.style.width)).toEqual([
      "8ch",
      "8ch",
    ]);
    expect(root(f).querySelector("app-source-view")).toBeNull();
    button(f, "Source")!.click();
    await settle(f);
    expect(root(f).querySelector("table")).toBeNull();
    expect((await source(f)).textContent).toContain("ada");
    button(f, "Table")!.click();
    await settle(f);
    expect(cells("tbody td")).toEqual(["ada", "a, b"]);
  });

  it("offers only the source of a table over 10 000 rows", async () => {
    const f = await render("/r/big.csv", text("h\n" + "r\n".repeat(10_001)));
    expect(root(f).querySelector("table")).toBeNull();
    expect(root(f).querySelector("hx-select-button")).toBeNull();
    expect(root(f).querySelector("header")!.textContent).toContain("Over 10,000 rows: source only");
    expect(await source(f)).toBeTruthy();
  });

  it("offers only the source of a table over 200 000 cells", async () => {
    const f = await render("/r/wide.csv", text(",".repeat(999) + "\n" + "r\n".repeat(200)));
    expect(root(f).querySelector("table")).toBeNull();
    expect(root(f).querySelector("hx-select-button")).toBeNull();
    expect(root(f).querySelector("header")!.textContent).toContain(
      "Over 200,000 cells: source only",
    );
    expect(await source(f)).toBeTruthy();
  });

  it.each(["/r/head.csv", "/r/head.tsv"])(
    "shows an empty state under the header of %s without data rows",
    async (path) => {
      const f = await render(path, text("name\n"));
      expect(root(f).querySelector('th[scope="col"]')!.textContent!.trim()).toBe("name");
      expect(root(f).querySelector('[role="status"]')!.textContent).toContain(
        "No data rows. Use Open in editor to add rows.",
      );
      tauri.answer("preview_read", () => text("name\nada\n"));
      tauri.emit("file-preview", { path });
      await settle(f);
      expect(root(f).querySelector("tbody td")!.textContent!.trim()).toBe("ada");
      expect(root(f).querySelector('[role="status"]')).toBeNull();
    },
  );

  it("shows an empty CSV file as source without a toggle", async () => {
    const f = await render("/r/empty.csv", text(""));
    expect(root(f).querySelector("hx-select-button")).toBeNull();
    expect((await source(f)).textContent).toBe("");
  });

  it("shows other text as source without a toggle", async () => {
    const f = await render("/r/a.ts", text("const a = 1;"));
    expect(root(f).querySelector("hx-select-button")).toBeNull();
    expect((await source(f)).textContent).toBe("const a = 1;");
  });

  it("opens http links in the browser and never navigates for other links", async () => {
    const f = await render("/r/a.md", text("[web](https://example.com) [rel](./b.md)"));
    const [web, rel] = [...root(f).querySelectorAll<HTMLAnchorElement>(".markdown a")];
    const opened = vi.spyOn(TestBed.inject(TauriBridge), "openUrl").mockResolvedValue();
    const webClick = new MouseEvent("click", { bubbles: true, cancelable: true });
    web.dispatchEvent(webClick);
    const relClick = new MouseEvent("click", { bubbles: true, cancelable: true });
    rel.dispatchEvent(relClick);
    expect(webClick.defaultPrevented).toBe(true);
    expect(relClick.defaultPrevented).toBe(true);
    expect(opened.mock.calls).toEqual([["https://example.com"]]);
  });

  it("is read-only", async () => {
    const f = await render("/r/a.ts", text("x"));
    const content = await source(f);
    expect(content.getAttribute("contenteditable")).toBe("false");
  });

  it("shows a notice for a binary file and for a file over 1 MiB", async () => {
    const binary = await render("/r/a.bin", { state: "binary", size: 10 });
    expect(root(binary).querySelector(".note")?.textContent).toContain("Binary file");
    expect(root(binary).querySelector(".cm-content")).toBeNull();
    TestBed.resetTestingModule();
    const large = await render("/r/big.md", {
      state: "too_large",
      size: 5 * 1024 * 1024,
      limit: 1024 * 1024,
    });
    expect(root(large).querySelector(".note")?.textContent).toContain("Too large to preview");
    expect(root(large).querySelector("hx-select-button")).toBeNull();
    expect(root(large).querySelector('[data-testid="rendered"]')).toBeNull();
  });

  it("shows the error of a file that cannot be read", async () => {
    const f = await render("/r/gone.md", new Error("The file does not exist"));
    expect(root(f).querySelector('[role="alert"]')?.textContent).toContain("does not exist");
  });

  it("follows the file: it is watched and read again on a change", async () => {
    let current = text("# One");
    tauri.answer("preview_read", () => current);
    const f = TestBed.createComponent(FilePreview);
    f.componentRef.setInput("path", "/r/PLAN.md");
    await settle(f);
    expect(tauri.calls("preview_watch")).toEqual([{ path: "/r/PLAN.md" }]);
    expect(root(f).querySelector("h1")?.textContent).toBe("One");
    current = text("# Two");
    tauri.emit("file-preview", { path: "/r/other.md" });
    await settle(f);
    expect(root(f).querySelector("h1")?.textContent).toBe("One");
    tauri.emit("file-preview", { path: "/r/PLAN.md" });
    await settle(f);
    expect(root(f).querySelector("h1")?.textContent).toBe("Two");
    f.destroy();
    expect(tauri.calls("preview_unwatch")).toContainEqual({ path: "/r/PLAN.md" });
    expect(tauri.unlisten).toHaveBeenCalledWith("file-preview");
  });

  it("shows the header actions as icons named by their label (#1955)", async () => {
    const f = await render("/r/PLAN.md", text("x"));
    for (const label of ["Rendered", "Source", "Edit", "Open in editor"]) {
      const b = button(f, label);
      expect(b, label).toBeDefined();
      expect(b!.textContent!.trim(), label).toBe("");
      expect(b!.querySelector("svg"), label).not.toBeNull();
    }
  });

  it("has Open in editor", async () => {
    const f = await render("/r/PLAN.md", text("x"));
    button(f, "Open in editor")!.click();
    await settle(f);
    expect(tauri.calls("open_in_editor")).toEqual([
      { path: "/r/PLAN.md", line: null, column: null },
    ]);
  });

  describe("a selection in the source", () => {
    const worktree = (agents: boolean) =>
      TestBed.configureTestingModule({
        providers: [
          {
            provide: SpacesStore,
            useValue: {
              snapshot: signal({ spaces: [{ cwd: "/r" }] }),
              panes: signal(
                new Map(
                  agents
                    ? [
                        [
                          "p1",
                          {
                            terminal_id: "p1",
                            tab_id: "t",
                            space_id: "s",
                            cwd: "/r",
                            agent: "claude",
                          },
                        ],
                      ]
                    : [],
                ),
              ),
            },
          },
        ],
      });

    async function select(from: number, to: number) {
      const f = await render("/r/a.ts", text("one\ntwo three\nfour"));
      const content = await source(f);
      const view = EditorView.findFromDOM(content as HTMLElement)!;
      view.dispatch({ selection: { anchor: from, head: to } });
      content.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
      f.detectChanges();
      return f;
    }
    const entry = (f: { nativeElement: HTMLElement }, id: string) =>
      f.nativeElement.querySelector<HTMLElement>(`[data-testid="selection-${id}"]`)!;

    it("offers Add as comment and Send to agent for a file in a worktree", async () => {
      worktree(false);
      const f = await select(8, 13);
      expect(entry(f, "add").textContent).toContain("Add as comment");
      expect(entry(f, "send").textContent).toContain("Send to agent");
    });

    it("has no menu for a file outside every space", async () => {
      TestBed.configureTestingModule({
        providers: [
          {
            provide: SpacesStore,
            useValue: { snapshot: signal({ spaces: [] }), panes: signal(new Map()) },
          },
        ],
      });
      const f = await select(8, 13);
      expect(f.nativeElement.querySelector("app-context-menu")).toBeNull();
    });

    it("adds the comment to the worktree and lists it", async () => {
      worktree(false);
      const f = await select(8, 13);
      entry(f, "send").click();
      await settle(f);
      expect(f.nativeElement.querySelector("app-comments-panel")!.textContent).toContain("a.ts:2");
    });

    it("sends the prompt of the selected line with the selection marked", async () => {
      worktree(true);
      tauri.answer("agent_prompt", () => ({ kind: "started", status: "working" }));
      const f = await select(8, 13);
      entry(f, "send").click();
      await settle(f);
      const prompt = tauri.calls("agent_prompt")[0] as { target: string; text?: string };
      expect(prompt.target).toBe("p1");
      expect(JSON.stringify(prompt)).toContain("a.ts:2");
      expect(JSON.stringify(prompt)).toContain("two three");
      expect(JSON.stringify(prompt)).toContain("Selected: ` three `");
    });
  });
});
