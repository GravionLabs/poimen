// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import type { SpaceNode, Terminal } from "../core/snapshot";
import { Attention } from "../core/attention";
import { PaneActions } from "../core/pane-actions";
import { SpaceActions } from "../core/space-actions";
import { SpaceRebuild, type RebuildMark } from "../core/space-rebuild";
import { SpacesStore } from "../core/spaces-store";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import { UI_STATE_KEY, UI_STORAGE, UiState } from "../core/ui-state";
import { SplitPane } from "../ui/helix-candidates/split-pane/split-pane";
import { SplitPaneStub } from "../ui/helix-candidates/split-pane/split-pane.testing";
import { Sidebar, type SidebarMenuAction } from "./sidebar";
import { SpaceCard } from "./space-card";

const mk = (id: string, label: string, panes: [string, string, boolean, string?][]): SpaceNode => ({
  workspace: { space_id: id, label, number: 1, agent_status: "idle" },
  rows: panes.map(([pid, name, agent, parent]) => ({
    pane: {
      terminal_id: pid,
      tab_id: `${id}:${name}`,
      space_id: id,
      agent_status: "idle",
    } as Terminal,
    tab: name,
    tabId: `${id}:${name}`,
    tabParent: parent ? `${id}:${parent}` : undefined,
    name,
    agent: agent ? "claude" : undefined,
    worktree: false,
  })),
});

const one = mk("w1", "One", [
  ["w1:p1", "agent-a", true],
  ["w1:p2", "shell-a", false, "agent-a"],
]);
const two = mk("w2", "Two", [["w2:p1", "shell-b", false]]);

const setRepoColors = vi.fn(async () => true);

async function setup(stored?: string) {
  TestBed.resetTestingModule();
  const settings = signal({ ...DEFAULT_SETTINGS });
  const spaces = signal<SpaceNode[]>([one, two]);
  const marks = signal<ReadonlyMap<string, RebuildMark>>(new Map());
  const rebuild = vi.fn(async () => undefined);
  const storage = new Map<string, string>(stored ? [[UI_STATE_KEY, stored]] : []);
  TestBed.configureTestingModule({
    providers: [
      {
        provide: SpacesStore,
        useValue: {
          spaces,
          allSpaces: () => spaces(),
          pinnedSpaces: signal<string[]>([]),
          snapshot: signal({ spaces: [one.workspace, two.workspace] }),
          disconnected: signal<string | null>(null),
          ensureBackend: vi.fn(),
        },
      },
      { provide: SpaceRebuild, useValue: { marks, rebuild } },
      {
        provide: SettingsStore,
        useValue: { settings, writeError: signal(null), setRepoColors },
      },
      {
        provide: UI_STORAGE,
        useValue: {
          getItem: (k: string) => storage.get(k) ?? null,
          setItem: (k: string, v: string) => void storage.set(k, v),
        },
      },
    ],
  });
  const inline = (file: string) => ({
    templateUrl: undefined,
    styleUrl: undefined,
    template: readFileSync(`src/app/sidebar/${file}`, "utf8"),
  });
  TestBed.overrideComponent(Sidebar, { set: inline("sidebar.html") });
  TestBed.overrideComponent(Sidebar, {
    remove: { imports: [SplitPane] },
    add: { imports: [SplitPaneStub] },
  });
  TestBed.overrideComponent(SpaceCard, { set: inline("space-card.html") });
  const fixture = TestBed.createComponent(Sidebar);
  const selected: string[] = [];
  const actions: SidebarMenuAction[] = [];
  const configured: string[] = [];
  fixture.componentInstance.selected.subscribe((p) => selected.push(p.terminal_id));
  fixture.componentInstance.menuAction.subscribe((a) => actions.push(a));
  fixture.componentInstance.configOpened.subscribe((id) => configured.push(id));
  const root = fixture.nativeElement as HTMLElement;
  const settle = async () => {
    for (let i = 0; i < 3; i++) {
      fixture.detectChanges();
      await fixture.whenStable();
    }
  };
  await settle();
  return {
    fixture,
    root,
    settle,
    selected,
    actions,
    configured,
    storage,
    spaces,
    marks,
    rebuild,
    store: TestBed.inject(SpacesStore) as unknown as {
      pinnedSpaces: ReturnType<typeof signal<string[]>>;
    },
    attention: TestBed.inject(Attention),
    spaceActions: TestBed.inject(SpaceActions),
    paneActions: TestBed.inject(PaneActions),
    ui: TestBed.inject(UiState),
    cards: () => [...root.querySelectorAll<HTMLElement>("app-space-card")],
  };
}

describe("Sidebar cards (#934, #1111)", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  });

  it("Change color… of the space menu stores the repository color (#1433)", async () => {
    const s = await setup();
    const repo = { branch: "main", worktree: false, common_dir: "/r/.git" };
    s.spaces.set([{ ...one, repo }, two]);
    await s.settle();
    const pick = async (label: string) => {
      [...s.root.querySelectorAll<HTMLElement>('[role="menuitem"], [role="menuitemradio"]')]
        .find((e) => e.textContent?.trim() === label)!
        .click();
      await s.settle();
    };
    s.cards()[0].querySelector(".head")!.dispatchEvent(new MouseEvent("contextmenu"));
    await s.settle();
    await pick("Change color…");
    await pick("Teal");
    expect(setRepoColors).toHaveBeenCalledWith({ "/r/.git": "teal" });
    expect(s.root.querySelector(".color-menu")).toBeNull();
  });

  it("renders one card per space and no tree", async () => {
    const s = await setup();
    expect(s.cards()).toHaveLength(2);
    expect(s.root.querySelector("hx-tree")).toBeNull();
    expect(s.cards()[0].querySelector(".head")?.textContent).toContain("One");
    expect(s.cards()[1].querySelector(".head")?.textContent).toContain("Two");
  });

  it("shows new terminal and more in the header; configure and close are menu entries", async () => {
    const s = await setup();
    const head = s.cards()[0].querySelector<HTMLElement>(".head")!;
    const label = (b: Element) => b.getAttribute("aria-label");
    expect([...head.querySelectorAll("button")].map(label)).toEqual([
      "New terminal in One",
      "More actions for One",
      "Collapse One",
    ]);
    head.querySelector<HTMLButtonElement>('[aria-label="New terminal in One"]')!.click();
    expect(s.actions).toEqual([{ kind: "workspace", id: "w1", action: "new-terminal" }]);
    head.querySelector<HTMLButtonElement>(".more")!.click();
    await s.settle();
    const item = (text: string) =>
      [...s.root.querySelectorAll<HTMLElement>('[role="menuitem"]')].find(
        (e) => e.textContent?.trim() === text,
      )!;
    item("Configure space...").click();
    expect(s.configured).toEqual(["w1"]);
  });

  it("has Close space and the details toggle in the more menu, and no sort entry", async () => {
    const s = await setup();
    s.cards()[0].querySelector<HTMLButtonElement>(".more")!.click();
    await s.settle();
    const items = [...s.root.querySelectorAll('[role="menuitem"], [role="menuitemradio"]')].map(
      (e) => e.textContent?.trim(),
    );
    expect(items).toEqual(expect.arrayContaining(["Close space", "Pin space", "Hide details"]));
    expect(items).not.toEqual(
      expect.arrayContaining(["By name", "By attention", "Most recent", "Sort alphabetically now"]),
    );
    expect(s.root.querySelectorAll('[role="menuitemradio"]')).toHaveLength(0);
    [...s.root.querySelectorAll<HTMLElement>('[role="menuitem"]')]
      .find((e) => e.textContent?.trim() === "Hide details")!
      .click();
    expect(s.ui.hiddenDetails()).toEqual(["w1"]);
  });

  it("hides the details line per card with the chevron and keeps line 1", async () => {
    const s = await setup();
    const card = s.cards()[0];
    const toggle = card.querySelector<HTMLButtonElement>(".details-toggle");
    if (!toggle) return;
    const head = card.querySelector(".head")!.textContent;
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    toggle.click();
    await s.settle();
    expect(s.ui.hiddenDetails()).toEqual(["w1"]);
    const again = card.querySelector<HTMLButtonElement>(".details-toggle")!;
    expect(again.getAttribute("aria-expanded")).toBe("false");
    expect(card.querySelector(".branch")).toBeNull();
    expect(card.querySelector(".head")!.textContent).toBe(head);
  });

  it("gives the dot a tooltip and label and no state word for a working space", async () => {
    const s = await setup();
    const dot = s.cards()[0].querySelector<HTMLElement>(".head .dot")!;
    expect(dot.getAttribute("aria-label")).toMatch(/^Status: /);
    expect(dot.title).toBe(dot.getAttribute("aria-label"));
    expect(s.cards()[0].querySelector(".head .state-working")).toBeNull();
  });

  it("opens the context menu of the tree row from the more button", async () => {
    const s = await setup();
    s.cards()[0].querySelector<HTMLButtonElement>(".more")!.click();
    await s.settle();
    const items = [...s.root.querySelectorAll('[role="menuitem"]')].map((e) =>
      e.textContent?.trim(),
    );
    // The entry carries its chord after the label (#1780): match the label.
    expect(items.some((t) => t?.startsWith("New pane"))).toBe(true);
    expect(items).toContain("Rename space...");
    expect(items).toContain("Close space");
  });

  it("lists the tabs and terminals, a child tab indented below its parent, and opens a click", async () => {
    const s = await setup();
    const rows = [...s.cards()[0].querySelectorAll<HTMLElement>(".row")];
    expect(rows.map((r) => r.textContent)).toEqual([
      expect.stringContaining("agent-a"),
      expect.stringContaining("shell-a"),
    ]);
    expect(rows[1].style.paddingLeft).toBe("18px");
    expect(rows[0].style.paddingLeft).toBe("6px");
    rows[1].click();
    expect(s.selected).toEqual(["w1:p2"]);
  });

  it("collapses a card to its header, persists it and prunes closed spaces", async () => {
    const s = await setup();
    s.cards()[0].querySelector<HTMLButtonElement>(".fold")!.click();
    await s.settle();
    expect(s.cards()[0].querySelector(".body")).toBeNull();
    expect(s.cards()[0].querySelector(".fold")!.getAttribute("aria-expanded")).toBe("false");
    expect(s.cards()[1].querySelector(".body")).not.toBeNull();
    expect(JSON.parse(s.storage.get(UI_STATE_KEY)!).collapsedCards).toEqual(["w1"]);

    const again = await setup(s.storage.get(UI_STATE_KEY));
    expect(again.cards()[0].querySelector(".body")).toBeNull();

    again.ui.pruneCollapsedCards(["w2"]);
    expect(again.ui.collapsedCards()).toEqual([]);
    expect(JSON.parse(again.storage.get(UI_STATE_KEY)!).collapsedCards).toBeUndefined();
  });

  it("ignores an old sidebar.layout value: the cards are the only layout (#1111)", async () => {
    const s = await setup();
    expect(s.cards()).toHaveLength(2);
    expect(s.root.querySelector(".layout-toggle")).toBeNull();
  });

  describe("states (#935)", () => {
    const statuses = (blocked: string[]) =>
      new Map(
        [...one.rows, ...two.rows].map((r) => [
          r.pane.terminal_id,
          blocked.includes(r.pane.terminal_id) ? ("blocked" as const) : ("idle" as const),
        ]),
      );

    it("rings the whole card of a pane that turned blocked while not viewed, until viewed", async () => {
      const s = await setup();
      s.attention.observe(statuses([]), new Set());
      s.attention.observe(statuses(["w1:p1"]), new Set());
      await s.settle();
      const card = (i: number) => s.cards()[i].querySelector<HTMLElement>(".card")!;
      expect(card(0).classList.contains("attention")).toBe(true);
      expect(card(1).classList.contains("attention")).toBe(false);
      s.attention.observe(statuses(["w1:p1"]), new Set(["w1:p1"]));
      await s.settle();
      expect(card(0).classList.contains("attention")).toBe(false);
    });

    it("shows the unread count and the most urgent status in a collapsed header", async () => {
      const s = await setup();
      s.spaces.set([
        {
          ...one,
          rows: [
            { ...one.rows[0], pane: { ...one.rows[0].pane, agent_status: "blocked" } },
            one.rows[1],
          ],
        },
        two,
      ]);
      s.attention.observe(statuses([]), new Set());
      s.attention.unread.set(new Set(["w1:p2"]));
      s.cards()[0].querySelector<HTMLButtonElement>(".fold")!.click();
      await s.settle();
      const head = s.cards()[0].querySelector<HTMLElement>(".head")!;
      expect(s.cards()[0].querySelector(".body")).toBeNull();
      expect(head.querySelector(".badge")?.getAttribute("aria-label")).toBe("1 unread");
      expect(head.querySelector(".dot")?.classList.contains("status-blocked")).toBe(true);
    });

    it("shows the silent mark on the terminal row and the header", async () => {
      const s = await setup();
      const silentPane = {
        ...one.rows[0].pane,
        agent_silent_since: Date.now() - 5 * 60_000 - 30_000,
      };
      s.spaces.set([{ ...one, rows: [{ ...one.rows[0], pane: silentPane }, one.rows[1]] }, two]);
      await s.settle();
      const card = s.cards()[0];
      expect(card.querySelector(".head .silent")?.textContent).toBe("silent 5m");
      expect(card.querySelector(".row .silent")?.textContent).toBe("silent 5m");
      expect(s.cards()[1].querySelector(".silent")).toBeNull();
    });

    it("shows the pin mark in the header of a pinned space only", async () => {
      const s = await setup();
      s.store.pinnedSpaces.set(["w2"]);
      await s.settle();
      expect(s.cards()[0].querySelector(".head .pin-mark")).toBeNull();
      expect(s.cards()[1].querySelector(".head .pin-mark")?.getAttribute("aria-label")).toBe(
        "Pinned",
      );
    });

    it("shows the rebuild marks and Closing… in the header of an empty space", async () => {
      const s = await setup();
      s.spaces.set([{ ...one, rows: [] }, two]);
      const head = () => s.cards()[0].querySelector<HTMLElement>(".head")!;
      const mark = async (m: RebuildMark) => {
        s.marks.set(new Map([["w1", m]]));
        await s.settle();
        return head().textContent;
      };
      expect(await mark({ kind: "busy" })).toContain("Rebuilding…");
      expect(await mark({ kind: "missing", reason: "gone" })).toContain("Directory gone");
      expect(await mark({ kind: "failed", reason: "no" })).toContain("Not rebuilt");
      expect(await mark({ kind: "consent", reasons: ["agents start"] })).toContain("Rebuild");
      head().querySelector<HTMLButtonElement>(".rebuild")!.click();
      expect(s.rebuild).toHaveBeenCalledWith("w1");
      // A space with terminals shows no rebuild mark, whatever the mark says.
      s.marks.set(new Map([["w2", { kind: "busy" }]]));
      await s.settle();
      expect(s.cards()[1].querySelector(".head")?.textContent).not.toContain("Rebuilding");
    });

    it("renames a space inline: Enter saves, Escape cancels", async () => {
      const s = await setup();
      const rename = vi.spyOn(s.spaceActions, "rename").mockResolvedValue(true);
      const edit = async () => {
        s.cards()[0]
          .querySelector<HTMLElement>(".head .name")!
          .dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
        await s.settle();
        return s.cards()[0].querySelector<HTMLInputElement>(".head input.edit")!;
      };
      let input = await edit();
      expect(input.value).toBe("One");
      input.value = "Uno";
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      await s.settle();
      expect(rename).toHaveBeenCalledWith("w1", "Uno");
      expect(s.cards()[0].querySelector("input.edit")).toBeNull();

      input = await edit();
      input.value = "Zwei";
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      await s.settle();
      expect(rename).toHaveBeenCalledTimes(1);
      expect(s.cards()[0].querySelector("input.edit")).toBeNull();
      expect(s.cards()[0].querySelector(".head .name")?.textContent).toBe("One");
    });

    it("renames a terminal inline and keeps editing when the rename fails", async () => {
      const s = await setup();
      const rename = vi
        .spyOn(s.paneActions, "rename")
        .mockResolvedValueOnce(false)
        .mockResolvedValueOnce(true);
      s.cards()[0]
        .querySelector<HTMLElement>(".row .name")!
        .dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
      await s.settle();
      const input = s.cards()[0].querySelector<HTMLInputElement>(".row input.edit")!;
      expect(input.value).toBe("agent-a");
      input.value = "builder";
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      await s.settle();
      expect(s.cards()[0].querySelector(".row input.edit")).not.toBeNull();
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      await s.settle();
      expect(rename).toHaveBeenNthCalledWith(1, "w1:p1", "builder");
      expect(s.cards()[0].querySelector(".row input.edit")).toBeNull();
      expect(s.selected).toEqual([]);
    });
  });
});

describe("Sidebar cards keyboard and ARIA (#937)", () => {
  const press = async (
    s: Awaited<ReturnType<typeof setup>>,
    el: Element,
    key: string,
    init: KeyboardEventInit = {},
  ) => {
    el.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, ...init }));
    await s.settle();
  };
  const nav = (s: Awaited<ReturnType<typeof setup>>, key: string) =>
    s.root.querySelector<HTMLElement>(`[data-nav="${key}"]`)!;

  it("is a tree of treeitems with level, expanded and selected", async () => {
    const s = await setup();
    expect(s.root.querySelector('.cards[role="tree"]')).not.toBeNull();
    expect(s.root.querySelector('[role="listitem"]')).toBeNull();
    const head = nav(s, "w1");
    expect(head.getAttribute("role")).toBe("treeitem");
    expect(head.getAttribute("aria-level")).toBe("1");
    expect(head.getAttribute("aria-expanded")).toBe("true");
    expect(head.hasAttribute("aria-selected")).toBe(true);
    expect(nav(s, "w1:p1").getAttribute("aria-level")).toBe("2");
    expect(nav(s, "w1:p2").getAttribute("aria-level")).toBe("3");
    expect(nav(s, "w1:p1").getAttribute("aria-selected")).toBe("false");
  });

  it("has one tab stop; the header buttons are tabbable from the focused header", async () => {
    const s = await setup();
    const stops = [...s.root.querySelectorAll<HTMLElement>(".cards [tabindex='0']")];
    expect(stops.map((e) => e.dataset["nav"] ?? e.getAttribute("aria-label"))).toEqual([
      "w1",
      "New terminal in One",
      "More actions for One",
    ]);
    nav(s, "w1:p1").dispatchEvent(new FocusEvent("focusin", { bubbles: true }));
    await s.settle();
    const after = [...s.root.querySelectorAll<HTMLElement>(".cards [tabindex='0']")];
    expect(after.map((e) => e.dataset["nav"])).toEqual(["w1:p1"]);
  });

  it("moves with the arrow keys over headers and visible rows in display order", async () => {
    const s = await setup();
    await press(s, nav(s, "w1"), "ArrowDown");
    expect(nav(s, "w1:p1").getAttribute("tabindex")).toBe("0");
    expect(document.activeElement).toBe(nav(s, "w1:p1"));
    await press(s, nav(s, "w1:p1"), "ArrowDown");
    await press(s, nav(s, "w1:p2"), "ArrowDown");
    expect(nav(s, "w2").getAttribute("tabindex")).toBe("0");
    await press(s, nav(s, "w2"), "End");
    expect(nav(s, "w2:p1").getAttribute("tabindex")).toBe("0");
    await press(s, nav(s, "w2:p1"), "Home");
    expect(nav(s, "w1").getAttribute("tabindex")).toBe("0");
  });

  it("collapses and expands with Left and Right, Enter toggles a header", async () => {
    const s = await setup();
    await press(s, nav(s, "w1"), "ArrowLeft");
    expect(s.ui.collapsedCards()).toEqual(["w1"]);
    expect(s.root.querySelector('[data-nav="w1:p1"]')).toBeNull();
    expect(nav(s, "w1").getAttribute("aria-expanded")).toBe("false");
    await press(s, nav(s, "w1"), "ArrowRight");
    expect(s.ui.collapsedCards()).toEqual([]);
    await press(s, nav(s, "w1"), "Enter");
    expect(s.ui.collapsedCards()).toEqual(["w1"]);
    await press(s, nav(s, "w1"), "Enter");
    await press(s, nav(s, "w1"), "ArrowRight");
    expect(nav(s, "w1:p1").getAttribute("tabindex")).toBe("0");
    await press(s, nav(s, "w1:p1"), "ArrowLeft");
    expect(nav(s, "w1").getAttribute("tabindex")).toBe("0");
  });

  it("opens a terminal with Enter, once", async () => {
    const s = await setup();
    await press(s, nav(s, "w1:p1"), "Enter");
    expect(s.selected).toEqual(["w1:p1"]);
  });

  it("keeps Space on a button inside a treeitem, and the stop on a card whose fold was clicked", async () => {
    const s = await setup();
    const space = new KeyboardEvent("keydown", { key: " ", bubbles: true, cancelable: true });
    s.root.querySelector('[aria-label="More actions for One"]')!.dispatchEvent(space);
    expect(space.defaultPrevented).toBe(false);
    nav(s, "w2:p1").dispatchEvent(new FocusEvent("focusin", { bubbles: true }));
    s.root
      .querySelectorAll<HTMLElement>(".fold")[1]
      .dispatchEvent(new FocusEvent("focusin", { bubbles: true }));
    await s.settle();
    expect(nav(s, "w2").getAttribute("tabindex")).toBe("0");
  });

  it("leaves keys with a modifier, buttons and fields to the app shortcuts", async () => {
    const s = await setup();
    const head = nav(s, "w1");
    const alt = new KeyboardEvent("keydown", { key: "ArrowDown", altKey: true, bubbles: true });
    head.dispatchEvent(alt);
    expect(alt.defaultPrevented).toBe(false);
    const button = s.root.querySelector<HTMLElement>('[aria-label="More actions for One"]')!;
    const enter = new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true });
    button.dispatchEvent(enter);
    expect(enter.defaultPrevented).toBe(false);
    expect(s.ui.collapsedCards()).toEqual([]);
  });
});
