// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed, type ComponentFixture } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { Attention } from "../core/attention";
import type { Terminal } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE } from "../core/ui-state";
import type { ChangeList, ChangedFile } from "./changes";
import { ChangesDrafts } from "./changes-drafts";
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

function file(path: string): ChangedFile {
  return {
    path,
    old_path: null,
    status: "modified",
    additions: 1,
    deletions: 1,
    binary: false,
    staged: true,
    conflicted: false,
    class: "source",
  };
}

const LIST: ChangeList = {
  base: "origin/release/next",
  scope: "base",
  from: "abc123",
  files: [file("a.ts"), file("b.ts"), file("c.ts")],
};

beforeEach(() => {
  tauri.reset();
  tauri.answer("changes_list", (args) => ({ ...LIST, scope: args?.["scope"] }));
  tauri.answer("changes_file", () => ({ state: "binary" }));
  const data = new Map<string, string>();
  TestBed.configureTestingModule({
    providers: [
      {
        provide: UI_STORAGE,
        useValue: {
          getItem: (k: string) => data.get(k) ?? null,
          setItem: (k: string, v: string) => void data.set(k, v),
        },
      },
      { provide: SpacesStore, useValue: { panes: signal(new Map<string, Terminal>()) } },
      { provide: Attention, useValue: new Attention() },
    ],
  });
});

afterEach(() => TestBed.resetTestingModule());

type View = ComponentFixture<ChangesView>;

async function settle(f: View): Promise<void> {
  for (let i = 0; i < 3; i++) {
    await new Promise<void>((r) => queueMicrotask(r));
    f.detectChanges();
    await f.whenStable();
  }
}

async function open(dir: string): Promise<View> {
  const f = TestBed.createComponent(ChangesView);
  f.componentRef.setInput("dir", dir);
  f.detectChanges();
  await settle(f);
  return f;
}

const all = (f: View, sel: string) => [
  ...(f.nativeElement as HTMLElement).querySelectorAll<HTMLElement>(sel),
];
const button = (f: View, text: string) =>
  all(f, "button").find((b) => b.textContent!.trim().startsWith(text))!;
const box = (f: View) => all(f, "textarea[aria-label='Commit message']")[0] as HTMLTextAreaElement;
const picked = (f: View) => all(f, ".file.picked").map((e) => e.getAttribute("data-path"));
const filter = (f: View) => all(f, "button.class[aria-pressed=true]").length;

async function type(f: View, text: string): Promise<void> {
  box(f).value = text;
  box(f).dispatchEvent(new Event("input"));
  await settle(f);
}

async function uncommitted(f: View): Promise<void> {
  button(f, "Uncommitted").click();
  await settle(f);
}

describe("Changes tab drafts", () => {
  it("shows the same scope, message, picked files and class filter in a new view", async () => {
    const first = await open("/repo");
    await uncommitted(first);
    await type(first, "fix: one");
    all(first, "button.class")[0].click();
    all(first, ".file")[0].click();
    all(first, ".file")[1].dispatchEvent(
      new MouseEvent("click", { shiftKey: true, bubbles: true }),
    );
    await settle(first);
    expect(picked(first)).toEqual(["a.ts", "b.ts"]);
    first.destroy();

    const again = await open("/repo");

    expect(box(again).value).toBe("fix: one");
    expect(picked(again)).toEqual(["a.ts", "b.ts"]);
    expect(filter(again)).toBe(1);
    expect(tauri.calls("changes_list").at(-1)).toMatchObject({ scope: "uncommitted" });
  });

  it("keeps the drafts of two directories apart", async () => {
    const first = await open("/repo");
    await uncommitted(first);
    await type(first, "fix: one");
    first.destroy();

    const other = await open("/other");
    expect(tauri.calls("changes_list").at(-1)).toEqual({ dir: "/other", scope: "base" });
    await uncommitted(other);
    expect(box(other).value).toBe("");
  });

  it("clears the message after a commit, also one that ends after the view is gone", async () => {
    let done: (out: string) => void = () => undefined;
    tauri.answer("changes_commit", () => new Promise<string>((resolve) => (done = resolve)));
    const first = await open("/repo");
    await uncommitted(first);
    await type(first, "fix: one");
    button(first, "Commit (").click();
    first.destroy();

    const again = await open("/repo");
    expect(box(again).value).toBe("fix: one");
    done("Committed.");
    await settle(again);

    expect(box(again).value).toBe("");
  });

  it("offers a message from a harness that reads the prompt from stdin", async () => {
    tauri.answer("get_harnesses", () => [
      { id: "gemini", available: true, printArgs: [], printStdin: true },
    ]);
    const f = await open("/repo");
    await uncommitted(f);
    expect(button(f, "Generate")).toBeDefined();
  });

  it("drops a generated message that arrives after the view is gone", async () => {
    let done: (text: string) => void = () => undefined;
    tauri.answer("get_harnesses", () => [
      { id: "claude", available: true, printArgs: ["-p", "{prompt}"] },
    ]);
    tauri.answer("changes_generate_message", () => new Promise<string>((r) => (done = r)));
    tauri.answer("changes_generate_cancel", () => null);
    const first = await open("/repo");
    await uncommitted(first);
    button(first, "Generate").click();
    first.destroy();

    done("feat: late");
    const again = await open("/repo");

    expect(box(again).value).toBe("");
    expect(tauri.calls("changes_generate_cancel")).toHaveLength(1);
  });
});

describe("ChangesDrafts", () => {
  it("gives a directory the same draft again and another one an empty draft", () => {
    const drafts = new ChangesDrafts();
    drafts.for("/repo").commitMessage.set("fix: one");

    expect(drafts.for("/repo").commitMessage()).toBe("fix: one");
    expect(drafts.for("/other").commitMessage()).toBe("");
    expect(drafts.for("/other").scope()).toBe("base");
  });
});
