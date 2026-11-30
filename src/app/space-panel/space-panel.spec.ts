// @vitest-environment jsdom
import { Component, inject, signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it } from "vitest";
import {
  DELIVER_TAB,
  EditorTabs,
  GITHUB_TAB,
  SCRIPTS_TAB,
  SETTINGS_TAB,
  changesTab,
  flowTab,
  previewTab,
  spaceTab,
} from "../core/editor-tabs";
import type { BranchPull, Space, SpaceNode } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { UI_STATE_KEY, UI_STORAGE, UiState, type UiStorage } from "../core/ui-state";
import { ActiveSpace } from "./active-space";
import { SECTIONS, SPACE_PANEL_SECTIONS, type SpacePanelSection } from "./sections";
import { SpacePanel } from "./space-panel";

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

@Component({ selector: "app-test-section", template: `files of {{ space()?.label }}` })
class TestSection {
  protected readonly space = inject(ActiveSpace).space;
}

const space = (id: string, extra: Partial<Space> = {}): Space => ({
  space_id: id,
  label: `space ${id}`,
  number: 1,
  agent_status: "unknown",
  cwd: `/work/${id}`,
  ...extra,
});

function fakeStorage(): UiStorage {
  const data = new Map<string, string>();
  return {
    getItem: (key) => data.get(key) ?? null,
    setItem: (key, value) => void data.set(key, value),
  };
}

const FILES: SpacePanelSection[] = [{ id: "files", title: "Files", component: TestSection }];

function render(
  storage: UiStorage = fakeStorage(),
  sections: readonly SpacePanelSection[] = FILES,
) {
  const nodes = signal<SpaceNode[]>([]);
  const pulls = signal(new Map<string, BranchPull>());
  const activeId = signal<string | null>(null);
  const snapshot = signal({
    spaces: [
      space("a"),
      space("b"),
      space("bare", { cwd: undefined }),
      space("far", { machine: "box" }),
    ],
    terminals: [],
    tabs: [],
  });
  const panes = signal(new Map([["t1", { terminal_id: "t1", space_id: "b" }]]));
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: UI_STORAGE, useValue: storage },
      { provide: EditorTabs, useValue: { activeId } },
      { provide: SpacesStore, useValue: { all: snapshot, snapshot, panes, spaces: nodes, pulls } },
      {
        provide: SPACE_PANEL_SECTIONS,
        useValue: sections,
      },
    ],
  });
  TestBed.overrideComponent(SpacePanel, { set: { styleUrl: undefined, styles: [] } });
  const fixture = TestBed.createComponent(SpacePanel);
  const el = fixture.nativeElement as HTMLElement;
  const settle = () => {
    TestBed.tick();
    fixture.detectChanges();
  };
  const show = (tab: string | null) => {
    activeId.set(tab);
    settle();
  };
  settle();
  const ui = TestBed.inject(UiState);
  const toggle = () => el.querySelector<HTMLButtonElement>(".section-toggle")!;
  const handle = el.querySelector<HTMLElement>(".resizer")!;
  return { el, ui, show, settle, snapshot, toggle, handle, nodes, pulls };
}

/** Puts the panel into a shell body next to a main area of `main` px; jsdom lays nothing out. */
function layOut(el: HTMLElement, panel: number, main: number): void {
  const body = document.createElement("div");
  const area = document.createElement("div");
  area.className = "hx-app-shell-main";
  body.append(area, el);
  area.getBoundingClientRect = () => ({ width: main }) as DOMRect;
  el.getBoundingClientRect = () => ({ width: panel }) as DOMRect;
}

const pointer = (type: string, clientX: number) =>
  Object.assign(new Event(type), { clientX, pointerId: 1, button: 0 });

describe("space panel: active space", () => {
  it("shows one empty state without sections while no space is active", () => {
    const { el, show } = render();
    expect(el.textContent).toContain("No space is active");
    expect(el.querySelector("section")).toBeNull();
    show(SETTINGS_TAB);
    expect(el.textContent).toContain("No space is active");
  });

  it("follows space overview, terminal, flow and changes tabs", () => {
    const { el, show } = render();
    show(spaceTab("a"));
    expect(el.querySelector(".title")?.textContent).toBe("space a");
    expect(el.textContent).toContain("files of space a");
    show("t1");
    expect(el.querySelector(".title")?.textContent).toBe("space b");
    show(changesTab("/work/a/src"));
    expect(el.querySelector(".title")?.textContent).toBe("space a");
    show(flowTab("t1"));
    expect(el.querySelector(".title")?.textContent).toBe("space b");
  });

  it("keeps the space for tabs without one and for no tab", () => {
    const { el, show } = render();
    show(spaceTab("a"));
    for (const tab of [
      previewTab("/work/b/x.md"),
      changesTab("/elsewhere"),
      SETTINGS_TAB,
      GITHUB_TAB,
      DELIVER_TAB,
      SCRIPTS_TAB,
      null,
    ]) {
      show(tab);
      expect(el.querySelector(".title")?.textContent, String(tab)).toBe("space a");
    }
  });

  it("goes back to the empty state when the active space is closed", () => {
    const { el, show, settle, snapshot } = render();
    show(spaceTab("a"));
    snapshot.update((s) => ({ ...s, spaces: s.spaces.filter((w) => w.space_id !== "a") }));
    settle();
    expect(el.textContent).toContain("No space is active");
  });

  it.each([
    ["bare", "no directory"],
    ["far", "remote machine"],
  ])("says why it shows no sections for the space %s", (id, text) => {
    const { el, show } = render();
    show(spaceTab(id));
    expect(el.querySelector(".note")?.textContent).toContain(text);
    expect(el.querySelector("section")).toBeNull();
  });
});

describe("space panel: sections", () => {
  it("collapses and expands a section", () => {
    const { el, show, settle, toggle } = render();
    show(spaceTab("a"));
    expect(toggle().getAttribute("aria-expanded")).toBe("true");
    toggle().click();
    settle();
    expect(toggle().getAttribute("aria-expanded")).toBe("false");
    expect(el.querySelector("app-test-section")).toBeNull();
    toggle().click();
    settle();
    expect(el.querySelector("app-test-section")).not.toBeNull();
  });
});

describe("space panel: section visibility", () => {
  const rules = SECTIONS.map((s) => ({ ...s, component: TestSection }));
  const titles = (el: HTMLElement) =>
    [...el.querySelectorAll("section")].map((s) => s.getAttribute("aria-label"));

  it("always shows Files, hides Changes outside a git repository and Checks without a pull request", () => {
    const { el, show, settle, nodes, pulls } = render(fakeStorage(), rules);
    const workspace = space("a");
    nodes.set([{ workspace, rows: [] }]);
    show(spaceTab("a"));
    expect(titles(el)).toEqual(["Files"]);

    nodes.set([{ workspace, rows: [], repo: { branch: "feat/x", worktree: false } }]);
    settle();
    expect(titles(el)).toEqual(["Files", "Changes"]);

    pulls.set(new Map([["/work/a", { number: 1 } as BranchPull]]));
    settle();
    expect(titles(el)).toEqual(["Files", "Changes", "Checks"]);
    // The pull request of another space's directory does not count.
    show(spaceTab("b"));
    expect(titles(el)).toEqual(["Files"]);
  });
});

describe("space panel: toggle, width and persistence", () => {
  it("starts hidden at 280px and remembers open state and width across a restart", () => {
    const storage = fakeStorage();
    const first = render(storage);
    expect(first.ui.spacePanel.open()).toBe(false);
    expect(first.el.style.width).toBe("280px");
    first.ui.spacePanel.toggle();
    first.ui.spacePanel.setWidth(360);
    const second = render(storage);
    expect(second.ui.spacePanel.open()).toBe(true);
    expect(second.el.style.width).toBe("360px");
    second.ui.spacePanel.toggle();
    expect(render(storage).ui.spacePanel.open()).toBe(false);
  });

  it("raises a stored width under the minimum and ignores a malformed one", () => {
    for (const [width, want] of [
      [10, "220px"],
      ["wide", "280px"],
    ] as const) {
      const storage = fakeStorage();
      storage.setItem(UI_STATE_KEY, JSON.stringify({ spacePanel: { open: true, width } }));
      expect(render(storage).el.style.width).toBe(want);
    }
  });

  it("drags the left edge between the minimum and what leaves the editor 320px", () => {
    const { el, ui, handle } = render();
    layOut(el, 280, 600);
    handle.dispatchEvent(pointer("pointerdown", 500));
    handle.dispatchEvent(pointer("pointermove", 400));
    expect(ui.spacePanel.width()).toBe(380);
    handle.dispatchEvent(pointer("pointermove", 0));
    expect(ui.spacePanel.width()).toBe(560);
    handle.dispatchEvent(pointer("pointermove", 900));
    expect(ui.spacePanel.width()).toBe(220);
    handle.dispatchEvent(pointer("pointerup", 900));
    handle.dispatchEvent(pointer("pointermove", 400));
    expect(ui.spacePanel.width()).toBe(220);
  });

  it("resizes from the width shown when the shell shrank the panel", () => {
    const { el, ui, handle } = render();
    ui.spacePanel.setWidth(700);
    layOut(el, 400, 320);
    handle.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight" }));
    expect(ui.spacePanel.width()).toBe(390);
  });

  it("resizes with the arrow keys, Home and End", () => {
    const { el, ui, handle } = render();
    layOut(el, 280, 600);
    const press = (key: string, shiftKey = false) =>
      handle.dispatchEvent(new KeyboardEvent("keydown", { key, shiftKey }));
    press("ArrowLeft");
    expect(ui.spacePanel.width()).toBe(290);
    press("ArrowRight", true);
    expect(ui.spacePanel.width()).toBe(250);
    press("End");
    expect(ui.spacePanel.width()).toBe(560);
    press("Home");
    expect(ui.spacePanel.width()).toBe(220);
  });
});
