// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { ChangedFile, ChangeList } from "../changes/changes";
import { Attention, type StatusChange } from "../core/attention";
import { EditorTabs } from "../core/editor-tabs";
import { ExternalEditor } from "../core/external-editor";
import type { Space, SpaceNode, Terminal } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { ActiveSpace } from "./active-space";
import { ChangesSection } from "./changes-section";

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

function file(path: string, over: Partial<ChangedFile> = {}): ChangedFile {
  return {
    path,
    old_path: null,
    status: "modified",
    additions: 2,
    deletions: 1,
    binary: false,
    staged: false,
    conflicted: false,
    ...over,
  };
}

const FILES = [
  file("src/a.ts"),
  file("gone.ts", { status: "deleted" }),
  file("new.png", { status: "untracked", binary: true }),
];

const list = (files: ChangedFile[]): ChangeList => ({
  base: "origin/release/next",
  scope: "base",
  from: "abc",
  files,
});

async function render(files: ChangedFile[] = FILES) {
  tauri.answer("changes_list", () => list(files));
  // The space's directory is below the repository's top level.
  tauri.answer("repo_root", () => "/repo");
  const space = signal<Space | undefined>({
    space_id: "a",
    label: "a",
    number: 1,
    agent_status: "unknown",
    cwd: "/repo/sub",
  });
  const nodes = signal<SpaceNode[]>([]);
  const panes = signal(new Map([["t1", { terminal_id: "t1", cwd: "/repo/sub/x" } as Terminal]]));
  const lastChanges = signal<readonly StatusChange[]>([]);
  const tabs = { openChanges: vi.fn(), openPreview: vi.fn() };
  const editor = { open: vi.fn(async () => true) };
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: ActiveSpace, useValue: { space } },
      { provide: SpacesStore, useValue: { spaces: nodes, panes } },
      { provide: Attention, useValue: { lastChanges } },
      { provide: EditorTabs, useValue: tabs },
      { provide: ExternalEditor, useValue: editor },
    ],
  });
  TestBed.overrideComponent(ChangesSection, { set: { styleUrl: undefined, styles: [] } });
  const fixture = TestBed.createComponent(ChangesSection);
  document.body.append(fixture.nativeElement);
  const el = fixture.nativeElement as HTMLElement;
  const settle = async () => {
    for (let i = 0; i < 3; i++) {
      TestBed.tick();
      await fixture.whenStable();
      await Promise.resolve();
    }
    fixture.detectChanges();
  };
  await settle();
  const row = (path: string) => el.querySelector<HTMLButtonElement>(`[data-path="${path}"]`)!;
  const entries = () => [...el.querySelectorAll<HTMLButtonElement>("[role=menuitem]")];
  const openMenu = async (path: string) => {
    row(path).dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    await settle();
  };
  const pick = async (label: string) => {
    entries()
      .find((e) => e.textContent?.includes(label))!
      .click();
    await settle();
  };
  return { el, settle, space, nodes, lastChanges, tabs, editor, row, entries, openMenu, pick };
}

beforeEach(() => {
  tauri.reset();
  document.body.replaceChildren();
});

describe("space panel: changes", () => {
  it("lists the changed files against the base with status and counts", async () => {
    const { row } = await render();
    expect(tauri.calls("changes_list")).toEqual([{ dir: "/repo/sub", scope: "base" }]);
    expect(row("src/a.ts").textContent?.replace(/\s+/g, "")).toBe("Ma.tssrc/+2−1");
    expect(row("gone.ts").textContent).toContain("D");
    expect(row("new.png").textContent).toContain("U");
    expect(row("new.png").textContent).toContain("bin");
  });

  it("compares a stacked pull request with its base branch", async () => {
    tauri.answer("repo_info", () => ({ "/repo/sub": { branch: "feat/b", worktree: false } }));
    tauri.answer("changes_pr_state", () => ({ branch: "feat/b", prBase: "feat/a" }));
    await render();
    expect(tauri.calls("changes_list")).toEqual([
      { dir: "/repo/sub", scope: "base", prBase: "feat/a" },
    ]);
  });

  it("opens the file's diff in the Changes tab of the directory on a click", async () => {
    const { row, tabs } = await render();
    row("src/a.ts").click();
    expect(tabs.openChanges).toHaveBeenCalledWith("/repo/sub", "src/a.ts");
    expect(tabs.openPreview).not.toHaveBeenCalled();
  });

  it("offers Preview and Open in external editor with paths from the repository root", async () => {
    const { openMenu, entries, pick, tabs, editor } = await render();
    await openMenu("src/a.ts");
    expect(entries().map((e) => e.textContent?.trim())).toEqual([
      "Preview",
      "Open in external editor",
    ]);
    await pick("Preview");
    expect(tabs.openPreview).toHaveBeenCalledWith("/repo/src/a.ts");
    expect(entries()).toEqual([]);
    await openMenu("src/a.ts");
    await pick("Open in external editor");
    expect(editor.open).toHaveBeenCalledWith("/repo/src/a.ts");
    expect(tabs.openChanges).not.toHaveBeenCalled();
  });

  it("disables both entries for a deleted file", async () => {
    const { openMenu, entries, pick, tabs, editor } = await render();
    await openMenu("gone.ts");
    expect(entries().map((e) => e.getAttribute("aria-disabled"))).toEqual(["true", "true"]);
    await pick("Preview");
    await pick("Open in external editor");
    expect(tabs.openPreview).not.toHaveBeenCalled();
    expect(editor.open).not.toHaveBeenCalled();
  });

  it("says when nothing changed", async () => {
    const { el } = await render([]);
    expect(el.textContent).toContain("No changes against origin/release/next.");
  });

  it("shows a failed read with a retry", async () => {
    const { el, settle, space } = await render([]);
    tauri.answer("changes_list", () => {
      throw "git diff failed";
    });
    space.update((s) => ({ ...s!, cwd: "/repo/other" }));
    await settle();
    expect(el.querySelector("hx-message")?.textContent).toContain("git diff failed");
    tauri.answer("changes_list", () => list(FILES));
    el.querySelector<HTMLButtonElement>(".retry")!.click();
    await settle();
    expect(el.querySelectorAll("[data-path]")).toHaveLength(3);
  });

  it("reads again for another directory, a new git state, a done agent and window focus", async () => {
    const { settle, space, nodes, lastChanges } = await render();
    const reads = () => tauri.calls("changes_list").length;
    nodes.set([{ workspace: space()!, rows: [], repo: { branch: "x", worktree: false } }]);
    await settle();
    expect(reads()).toBe(2);
    // The same git state is no reason to read.
    nodes.update((n) => [...n]);
    await settle();
    expect(reads()).toBe(2);
    lastChanges.set([{ paneId: "t1", status: "blocked" } as StatusChange]);
    await settle();
    expect(reads()).toBe(2);
    lastChanges.set([{ paneId: "t1", status: "done" } as StatusChange]);
    await settle();
    expect(reads()).toBe(3);
    window.dispatchEvent(new Event("focus"));
    await settle();
    expect(reads()).toBe(4);
    space.update((s) => ({ ...s!, space_id: "b", cwd: "/repo/b" }));
    await settle();
    expect(tauri.calls("changes_list").at(-1)).toEqual({ dir: "/repo/b", scope: "base" });
  });
});
