// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { Component, EventEmitter, Input, Output } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import type { TabTree, Terminal } from "../core/snapshot";
import type { Mode } from "../core/backend";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import { TerminalView } from "../terminal-view/terminal-view";
import { SplitLayout } from "../ui/split-layout/split-layout";
import { TabLayout, cycleFocus } from "./tab-layout";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

@Component({
  selector: "app-terminal-view",
  template: '<textarea class="xterm-helper-textarea"></textarea>',
  host: { "[attr.data-terminal]": "pane.terminal_id" },
})
class TerminalViewStub {
  @Input() pane!: Terminal;
  @Input() wanted: Mode = "observe";
  @Input() takesFocus = true;
  @Output() readonly modeChange = new EventEmitter<{ mode: Mode; blocked: string | null }>();
  @Output() readonly sized = new EventEmitter<{ cols: number; rows: number }>();
}

const leaf = (terminal_id: string): TabTree => ({ kind: "terminal", terminal_id });
// t1 | (t2 over t3): the outer split goes right at 0.3, the inner one down at 0.5.
const tree: TabTree = {
  kind: "split",
  split_id: "split1",
  direction: "right",
  ratio: 0.3,
  children: [
    leaf("t1"),
    {
      kind: "split",
      split_id: "split2",
      direction: "down",
      ratio: 0.5,
      children: [leaf("t2"), leaf("t3")],
    },
  ],
};
const term = (id: string): Terminal => ({
  terminal_id: id,
  tab_id: "tab1",
  space_id: "s1",
  agent_status: "idle",
});
const panes = new Map(["t1", "t2", "t3"].map((id) => [id, term(id)]));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
    errorOnUnknownElements: true,
  });
});

function setup(
  root: TabTree = tree,
  focused: string | null = "t1",
  shortcuts: Record<string, string> = {},
) {
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({});
  TestBed.overrideComponent(SplitLayout, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/ui/split-layout/split-layout.html", "utf8"),
    },
  });
  TestBed.overrideComponent(TabLayout, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/tab-layout/tab-layout.html", "utf8"),
    },
  });
  TestBed.overrideComponent(TabLayout, {
    remove: { imports: [TerminalView] },
    add: { imports: [TerminalViewStub] },
  });
  TestBed.inject(SettingsStore)["_settings"].set({
    ...DEFAULT_SETTINGS,
    shortcuts: { ...DEFAULT_SETTINGS.shortcuts, ...shortcuts },
  });
  const fixture = TestBed.createComponent(TabLayout);
  const c = fixture.componentInstance;
  c.tabId = "tab1";
  c.root = root;
  c.panes = panes;
  c.focused = focused;
  c.wanted = "control";
  const log = {
    ratios: [] as { splitId: string; ratio: number }[],
    focus: [] as string[],
    actions: [] as { terminalId: string; action: string }[],
  };
  c.ratioChange.subscribe((r) => log.ratios.push(r));
  c.focusChange.subscribe((f) => log.focus.push(f));
  c.paneAction.subscribe((a) => log.actions.push(a));
  fixture.detectChanges();
  const el = fixture.nativeElement as HTMLElement;
  return { fixture, el, c, log };
}

describe("TabLayout", () => {
  it("renders one terminal view per leaf in the nesting of the tree", () => {
    const { el } = setup();
    const outer = el.querySelector(":scope > app-split-layout")!;
    expect(outer).toBeTruthy();
    expect(el.querySelectorAll("app-terminal-view")).toHaveLength(3);
    expect(outer.querySelectorAll("app-split-layout")).toHaveLength(1);
    // t1 sits directly in the outer split; t2 and t3 in the inner one.
    expect(outer.querySelector(":scope > .pane > .leaf")?.getAttribute("data-terminal")).toBe("t1");
    const inner = outer.querySelector("app-split-layout")!;
    expect(
      [...inner.querySelectorAll(".leaf")].map((l) => l.getAttribute("data-terminal")),
    ).toEqual(["t2", "t3"]);
  });

  it("takes the share of each split from its ratio", () => {
    const { el } = setup();
    const outer = el.querySelector(":scope > app-split-layout")!;
    const [first, second] = [...outer.querySelectorAll<HTMLElement>(":scope > .pane")];
    expect(first.style.flexGrow).toBe("0.3");
    expect(Number(second.style.flexGrow)).toBeCloseTo(0.7);
  });

  it("gives the wanted mode to the focused leaf only", () => {
    const { fixture, el } = setup();
    const modes = () =>
      [...el.querySelectorAll(".leaf")].map((l) => [
        l.getAttribute("data-terminal"),
        l.classList.contains("focused"),
      ]);
    expect(modes()).toEqual([
      ["t1", true],
      ["t2", false],
      ["t3", false],
    ]);
    fixture.componentRef.setInput("focused", "t3");
    fixture.detectChanges();
    expect(modes().find(([, f]) => f)?.[0]).toBe("t3");
  });

  it("tells only the focused leaf to take the focus", () => {
    const { fixture } = setup(tree, "t2");
    const told = () =>
      fixture.debugElement
        .queryAll((d) => d.name === "app-terminal-view")
        .map((d) => d.componentInstance as TerminalViewStub)
        .filter((v) => v.takesFocus)
        .map((v) => v.pane.terminal_id);
    expect(told()).toEqual(["t2"]);
    fixture.componentRef.setInput("focused", "t3");
    fixture.detectChanges();
    expect(told()).toEqual(["t3"]);
  });

  it("reports focus entering a leaf only when it is not the focused one already", () => {
    const { el, log } = setup();
    for (const id of ["t1", "t2"]) {
      el.querySelector(`[data-terminal="${id}"]`)!.dispatchEvent(
        new FocusEvent("focusin", { bubbles: true }),
      );
    }
    expect(log.focus).toEqual(["t2"]);
  });

  it("reports the ratio of the dragged divider with its split id", () => {
    const { el, log } = setup();
    const dividers = el.querySelectorAll<HTMLElement>("hx-splitter");
    // The outer divider comes first in document order, the inner one after it.
    dividers[0].dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
    dividers[1].dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
    expect(log.ratios[0].splitId).toBe("split1");
    expect(log.ratios[0].ratio).toBeCloseTo(0.32);
    expect(log.ratios[1].splitId).toBe("split2");
    expect(log.ratios[1].ratio).toBeCloseTo(0.52);
  });

  it("moves focus with a click on a leaf", () => {
    const { el, log } = setup();
    el.querySelector('[data-terminal="t2"]')!.dispatchEvent(
      new Event("pointerdown", { bubbles: true }),
    );
    expect(log.focus).toEqual(["t2"]);
  });

  // The platform is not macOS in jsdom: `CmdOrCtrl` is Ctrl.
  const press = (el: HTMLElement, key: string, init: KeyboardEventInit = {}) => {
    const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init });
    el.querySelector('[data-terminal="t3"]')!.dispatchEvent(event);
    return event;
  };
  const chord = { ctrlKey: true, altKey: true };

  it("leaves Alt+arrows to the focused field or program", () => {
    const { el, log } = setup(tree, "t3");
    for (const key of ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"]) {
      expect(press(el, key, { altKey: true }).defaultPrevented).toBe(false);
    }
    expect(log.focus).toEqual([]);
  });

  it("moves focus with Ctrl+Alt+Down and Up in tree order, wrapping, and keeps the key", () => {
    const { el, log } = setup(tree, "t3");
    expect(press(el, "ArrowDown", chord).defaultPrevented).toBe(true);
    expect(press(el, "ArrowUp", chord).defaultPrevented).toBe(true);
    expect(log.focus).toEqual(["t1", "t2"]);
  });

  it("puts the keyboard focus into the terminal of the pane it moves to", () => {
    vi.useFakeTimers();
    const { el } = setup(tree, "t3");
    press(el, "ArrowDown", chord);
    vi.runAllTimers();
    vi.useRealTimers();
    const view = el.ownerDocument.activeElement?.closest("app-terminal-view");
    expect(view?.getAttribute("data-terminal")).toBe("t1");
  });

  it("moves focus with a rebound key", () => {
    const { el, log } = setup(tree, "t3", { focusNextPane: "CmdOrCtrl+Shift+Y" });
    press(el, "Y", { ctrlKey: true, shiftKey: true });
    expect(log.focus).toEqual(["t1"]);
    expect(press(el, "ArrowDown", chord).defaultPrevented).toBe(false);
    expect(log.focus).toEqual(["t1"]);
  });

  it("offers split right, split down and close pane in the context menu of a leaf", () => {
    const { fixture, el, log } = setup();
    el.querySelector('[data-terminal="t2"]')!.dispatchEvent(
      new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 10, clientY: 20 }),
    );
    fixture.detectChanges();
    const items = [...el.querySelectorAll<HTMLButtonElement>(".menu button")];
    expect(items.map((b) => b.textContent!.trim())).toEqual([
      "Open editor",
      "Split right",
      "Split down",
      "Close pane",
    ]);
    expect(log.focus).toEqual(["t2"]);
    items[2].click();
    fixture.detectChanges();
    expect(log.actions).toEqual([{ terminalId: "t2", action: "split-down" }]);
    expect(el.querySelector(".menu")).toBeNull();
  });

  it("offers a restart on the new host only for a terminal on an older host", () => {
    const { fixture, el, log } = setup();
    fixture.componentRef.setInput(
      "panes",
      new Map([
        ["t1", term("t1")],
        ["t2", { ...term("t2"), host_version: "0.15.0", host_bundled_version: "0.16.0" }],
        ["t3", { ...term("t3"), host_version: "0.16.0", host_bundled_version: "0.16.0" }],
      ]),
    );
    fixture.detectChanges();
    const open = (id: string): string[] => {
      el.querySelector(`[data-terminal="${id}"]`)!.dispatchEvent(
        new MouseEvent("contextmenu", { bubbles: true, cancelable: true }),
      );
      fixture.detectChanges();
      return [...el.querySelectorAll<HTMLButtonElement>(".menu button")].map((b) =>
        b.textContent!.trim(),
      );
    };
    expect(open("t3")).not.toContain("Restart terminal on the new host...");
    expect(open("t2")).toEqual([
      "Open editor",
      "Split right",
      "Split down",
      "Restart terminal on the new host...",
      "Close pane",
    ]);
    el.querySelectorAll<HTMLButtonElement>(".menu button")[3].click();
    expect(log.actions).toEqual([{ terminalId: "t2", action: "restart" }]);
  });

  it("reports Open editor for the leaf", () => {
    const { fixture, el, log } = setup();
    el.querySelector('[data-terminal="t2"]')!.dispatchEvent(
      new MouseEvent("contextmenu", { bubbles: true, cancelable: true }),
    );
    fixture.detectChanges();
    el.querySelector<HTMLButtonElement>(".menu button")!.click();
    expect(log.actions).toEqual([{ terminalId: "t2", action: "open-editor" }]);
  });

  it("leaves out a leaf whose terminal is not in the snapshot", () => {
    const { fixture, el } = setup();
    fixture.componentRef.setInput("panes", new Map([["t1", term("t1")]]));
    fixture.detectChanges();
    expect(el.querySelectorAll("app-terminal-view")).toHaveLength(1);
  });
});

describe("cycleFocus", () => {
  it("steps through the leaves and wraps", () => {
    const leaves = ["a", "b", "c"];
    expect(cycleFocus(leaves, "a", 1)).toBe("b");
    expect(cycleFocus(leaves, "c", 1)).toBe("a");
    expect(cycleFocus(leaves, "a", -1)).toBe("c");
  });

  it("starts at the first leaf for an unknown or missing focus, and is null without leaves", () => {
    expect(cycleFocus(["a", "b"], "zz", -1)).toBe("a");
    expect(cycleFocus(["a", "b"], null, 1)).toBe("a");
    expect(cycleFocus([], "a", 1)).toBeNull();
  });
});
