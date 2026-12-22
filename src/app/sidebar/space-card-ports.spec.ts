// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import type { SpaceNode, Terminal } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import { TauriBridge } from "../core/tauri";
import { UI_STORAGE } from "../core/ui-state";
import { Sidebar } from "./sidebar";
import { inlineSpaceCard } from "./space-card.mock";

const space = (panes: Partial<Terminal>[]): SpaceNode => ({
  workspace: {
    space_id: "w1",
    label: "One",
    number: 1,
    agent_status: "idle",
  },
  rows: panes.map((p, i) => ({
    pane: {
      terminal_id: `t${i}`,
      tab_id: `b${i}`,
      space_id: "w1",
      agent_status: "idle",
      ...p,
    } as Terminal,
    name: `t${i}`,
    worktree: false,
    tab: "t",
  })),
});

async function setup(panes: Partial<Terminal>[]) {
  TestBed.resetTestingModule();
  const openUrl = vi.fn(async () => undefined);
  TestBed.configureTestingModule({
    providers: [
      {
        provide: SpacesStore,
        useValue: {
          spaces: signal([space(panes)]),
          disconnected: signal<string | null>(null),
          ensureBackend: vi.fn(),
        },
      },
      {
        provide: SettingsStore,
        useValue: {
          settings: signal(DEFAULT_SETTINGS),
          writeError: signal(null),
        },
      },
      { provide: TauriBridge, useValue: { openUrl } },
      { provide: UI_STORAGE, useValue: null },
    ],
  });
  inlineSpaceCard();
  TestBed.overrideComponent(Sidebar, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/sidebar/sidebar.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(Sidebar);
  for (let i = 0; i < 3; i++) {
    fixture.detectChanges();
    await fixture.whenStable();
  }
  return { root: fixture.nativeElement as HTMLElement, openUrl, fixture };
}

describe("space card ports (#1376)", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  });

  it("shows a tag with an open button per local port, once each", async () => {
    const { root } = await setup([{ listening_ports: [5173, 3000] }, { listening_ports: [3000] }]);
    const tags = [...root.querySelectorAll<HTMLElement>(".ports hx-tag")];
    expect(tags.map((t) => t.textContent?.replace(/\s+/g, " ").trim())).toEqual([
      ":3000 Open",
      ":5173 Open",
    ]);
    expect(tags[0].querySelector("button")?.getAttribute("aria-label")).toBe(
      "Open http://localhost:3000",
    );
  });

  it("opens the port on localhost in the system browser", async () => {
    const { root, openUrl } = await setup([{ listening_ports: [3000] }]);
    root.querySelector<HTMLButtonElement>(".ports button.open-port")!.click();
    expect(openUrl).toHaveBeenCalledWith("http://localhost:3000");
  });

  it("says that a port of a machine is remote and offers no link", async () => {
    const { root, openUrl } = await setup([{ listening_ports: [8080], machine: "build" }]);
    const tag = root.querySelector<HTMLElement>(".ports hx-tag")!;
    expect(tag.textContent).toContain(":8080 on build");
    expect(tag.textContent).toContain("remote");
    expect(tag.querySelector("button")).toBeNull();
    expect(openUrl).not.toHaveBeenCalled();
  });

  it("sets the label in its own span, the same class as the open button shares", async () => {
    const { root } = await setup([{ listening_ports: [3000] }]);
    const label = root.querySelector<HTMLElement>(".ports hx-tag .port-label");
    expect(label?.textContent?.trim()).toBe(":3000");
    const open = root.querySelector<HTMLButtonElement>(".ports hx-tag button.open-port");
    expect(open).not.toBeNull();
    // The font rule of the tag names both classes in one selector list (port-tags.ts).
    const source = readFileSync("src/app/ui/port-tags/port-tags.ts", "utf8");
    expect(source).toMatch(
      /\.port-label,\s*\.open-port\s*\{[^}]*font-size:\s*var\(--h-font-size-xs\)/,
    );
  });

  it("hides the port line with the details and shows it again", async () => {
    const { root, fixture } = await setup([{ listening_ports: [3000] }]);
    expect(root.querySelector(".ports")).not.toBeNull();
    root.querySelector<HTMLButtonElement>("button.details-toggle")!.click();
    fixture.detectChanges();
    expect(root.querySelector(".ports")).toBeNull();
    root.querySelector<HTMLButtonElement>("button.details-toggle")!.click();
    fixture.detectChanges();
    expect(root.querySelector(".ports")).not.toBeNull();
  });

  it("has the info toggle for a card with ports and no details line", async () => {
    const { root } = await setup([{ listening_ports: [3000] }]);
    expect(root.querySelector(".details-toggle")).not.toBeNull();
  });

  it("shows nothing without ports or without the field", async () => {
    const { root } = await setup([{}, { listening_ports: [] }]);
    expect(root.querySelector(".ports")).toBeNull();
  });

  const eight = [9004, 9003, 9002, 9001, 9000, 5173, 4200, 3000];
  const texts = (nodes: Iterable<Element>) =>
    [...nodes].map((n) => n.textContent?.replace(/\s+/g, " ").trim());

  const line = (root: HTMLElement) =>
    root.querySelector<HTMLElement>('[role="group"][aria-label="Listening ports"]')!;
  const moreButton = (root: HTMLElement) =>
    line(root).querySelector<HTMLButtonElement>('button[aria-label^="Show all"]');

  async function openAll(panes: Partial<Terminal>[]) {
    const view = await setup(panes);
    document.body.appendChild(view.root);
    const more = moreButton(view.root)!;
    more.focus();
    more.click();
    view.fixture.detectChanges();
    await view.fixture.whenStable();
    const popover = () =>
      document.querySelector<HTMLElement>('[role="dialog"][aria-label="Listening ports"]');
    return { ...view, more, popover };
  }

  it("shows three ports as three tags without a button for more (#2433)", async () => {
    const { root } = await setup([{ listening_ports: [3000, 4200, 5173] }]);
    expect(line(root).querySelectorAll("hx-tag")).toHaveLength(3);
    expect(moreButton(root)).toBeNull();
  });

  it("shows the first three of eight ports and a button for the rest", async () => {
    const { root } = await setup([{ listening_ports: eight }]);
    expect(texts(line(root).querySelectorAll("hx-tag"))).toEqual([
      ":3000 Open",
      ":4200 Open",
      ":5173 Open",
    ]);
    const more = moreButton(root)!;
    expect(more.textContent?.trim()).toBe("+5");
    expect(more.getAttribute("aria-label")).toBe("Show all 8 ports");
    expect(more.getAttribute("tabindex")).toBe(
      line(root).querySelector('button[aria-label^="Open"]')!.getAttribute("tabindex"),
    );
  });

  it("lists all ports in a popover that does not select the space", async () => {
    const { root, fixture, openUrl, popover } = await openAll([
      { listening_ports: eight },
      { listening_ports: [8080], machine: "build" },
    ]);
    const opened = vi.fn();
    root.addEventListener("click", opened);
    const tags = [...popover()!.querySelectorAll("hx-tag")];
    expect(tags).toHaveLength(9);
    expect(texts(tags.slice(7))).toEqual([":9004 Open", ":8080 on buildremote"]);
    expect(tags[8].querySelector("button")).toBeNull();
    tags[7].querySelector<HTMLButtonElement>("button")!.click();
    moreButton(root)!.click();
    fixture.detectChanges();
    expect(openUrl).toHaveBeenCalledWith("http://localhost:9004");
    expect(opened).not.toHaveBeenCalled();
    root.remove();
  });

  it("closes the popover on Escape and returns the focus to the button", async () => {
    const { root, fixture, more, popover } = await openAll([{ listening_ports: eight }]);
    expect(popover()!.contains(document.activeElement)).toBe(true);
    document.activeElement!.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
    );
    fixture.detectChanges();
    expect(popover()).toBeNull();
    expect(document.activeElement).toBe(more);
    root.remove();
  });

  it("closes the popover on a click outside and returns the focus to the button", async () => {
    const { root, fixture, more, popover } = await openAll([{ listening_ports: eight }]);
    const outside = document.body.appendChild(document.createElement("button"));
    outside.focus();
    outside.click();
    fixture.detectChanges();
    expect(popover()).toBeNull();
    expect(document.activeElement).toBe(more);
    outside.remove();
    root.remove();
  });
});
