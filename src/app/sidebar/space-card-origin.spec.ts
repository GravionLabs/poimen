// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import type { HxTreeNode } from "@gravionlabs/helix-ui";
import { beforeAll, describe, expect, it } from "vitest";
import { Machines, type MachineStatus } from "../core/machines";
import { derivedRepoColor, repoColorLabel, repoColorToken } from "../core/repo-color";
import { SpacesStore } from "../core/spaces-store";
import { UI_STORAGE } from "../core/ui-state";
import type { SpaceData } from "./sidebar";
import { SpaceCard, originColor } from "./space-card";
import { inlineSpaceCard } from "./space-card.mock";
import { spaceNodes } from "./space-nodes";

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized
  }
});

const status = (name: string, state: MachineStatus["state"] = "connected"): MachineStatus =>
  ({
    name,
    ssh: name,
    reposDir: "~",
    state,
    serverVersion: "1",
    error: "",
  }) as MachineStatus;

function node(id: string): HxTreeNode<SpaceData> {
  return {
    key: id,
    label: "api",
    data: {
      kind: "workspace",
      status: "idle",
      lines: [[{ kind: "name", text: "api" }]],
      workspace: {
        space_id: id,
        label: "api",
        number: 1,
        agent_status: "idle",
      },
      member: false,
    },
    children: [],
  } as unknown as HxTreeNode<SpaceData>;
}

function setup(
  id: string,
  machines: MachineStatus[],
  blocked: string | null = null,
  space = node(id),
) {
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: Machines, useValue: { machines: signal(machines) } },
      {
        provide: SpacesStore,
        useValue: {
          spaces: signal([]),
          remoteSpaces: () => [],
          pinnedSpaces: signal([]),
        },
      },
      {
        provide: UI_STORAGE,
        useValue: { getItem: () => null, setItem: () => undefined },
      },
    ],
  });
  inlineSpaceCard();
  const fixture = TestBed.createComponent(SpaceCard);
  fixture.componentInstance.node = space;
  fixture.componentInstance.blocked = blocked;
  fixture.detectChanges();
  const el = fixture.nativeElement as HTMLElement;
  return {
    el,
    card: el.querySelector(".card")!,
    mark: el.querySelector(".origin-mark"),
  };
}

describe("space card origin (#1074)", () => {
  it("shows the computer symbol on a local card, without a stripe", () => {
    const { card, mark } = setup("s1", [status("box")]);
    expect(mark?.getAttribute("aria-label")).toBe("This computer");
    expect(mark?.getAttribute("title")).toBe("This computer");
    expect(mark?.getAttribute("role")).toBe("img");
    expect(card.getAttribute("aria-label")).toBe("api, This computer");
    expect(card.hasAttribute("data-origin")).toBe(false);
  });

  it("shows the directory symbol also while no machine is configured, without naming the computer", () => {
    const { card, mark } = setup("s1", []);
    expect(mark?.getAttribute("aria-label")).toBe("This computer");
    // The shared folder icon (#1430).
    expect(mark?.matches("app-icon")).toBe(true);
    expect(mark?.querySelector("path")?.getAttribute("d")).toMatch(/^M20 20a2 2/);
    expect(card.getAttribute("aria-label")).toBe("api");
  });

  it("shows the machine symbol, name and stripe on a remote card", () => {
    const { card, mark } = setup("box::s1", [status("box")]);
    expect(mark?.getAttribute("aria-label")).toBe("Machine box");
    expect(mark?.querySelector("title")?.textContent).toBe("Machine box");
    expect(mark?.getAttribute("role")).toBe("img");
    expect(card.getAttribute("data-origin")).toBe(String(originColor("box")));
    expect(card.getAttribute("aria-label")).toBe("api, Machine box");
  });

  it("is information: not a button, not focusable", () => {
    const { mark } = setup("box::s1", [status("box")]);
    expect(mark?.closest("button")).toBeNull();
    expect(mark?.hasAttribute("tabindex")).toBe(false);
  });

  it("gives the reason as the tooltip of a machine that is not connected", () => {
    const { card, mark } = setup(
      "box::s1",
      [status("box", "offline")],
      "box is offline: timed out",
    );
    expect(card.classList.contains("offline")).toBe(true);
    expect(mark?.getAttribute("aria-label")).toBe("Machine box");
    expect(mark?.querySelector("title")?.textContent).toBe(
      "Machine box: box is offline: timed out",
    );
  });

  it("follows a renamed machine: new name, label and stable color per name", () => {
    const old = setup("box::s1", [status("box")]);
    const renamed = setup("lab::s1", [status("lab")]);
    expect(renamed.mark?.getAttribute("aria-label")).toBe("Machine lab");
    expect(renamed.card.getAttribute("data-origin")).toBe(String(originColor("lab")));
    expect(originColor("lab")).toBe(originColor("lab"));
    expect(old.mark?.getAttribute("aria-label")).toBe("Machine box");
  });
});

describe("space card details icons (#1430)", () => {
  it("draws the branch and the directory with the shared icons", () => {
    const space = node("s1");
    space.data!.lines.push([
      { kind: "text", text: "main", token: "branch" },
      { kind: "text", text: "~/src/other", token: "dir", tip: "~/src/other" },
    ] as SpaceData["lines"][number]);
    const { el } = setup("s1", [], null, space);
    const first = (selector: string) =>
      el.querySelector(`${selector} app-icon path`)?.getAttribute("d");
    expect(first(".branch")).toBe("M6 3v12");
    expect(first(".dir")).toMatch(/^M20 20a2 2/);
  });
});

describe("space card repository mark (#1433)", () => {
  const spaces = (commonDir?: string) =>
    spaceNodes([
      {
        workspace: { space_id: "s1", label: "api", number: 1, agent_status: "idle" },
        rows: [],
        ...(commonDir ? { repo: { branch: "main", worktree: false, common_dir: commonDir } } : {}),
      },
    ])[0];
  const mark = (space: HxTreeNode<SpaceData>) =>
    setup("s1", [], null, space).el.querySelector(".repo-mark");

  it("marks the card of a repository with its color, named for assistive tech", () => {
    const el = mark(spaces("/src/api/.git"));
    const color = derivedRepoColor("/src/api/.git");
    expect(el?.getAttribute("data-repo-color")).toBe(color);
    expect(el?.getAttribute("role")).toBe("img");
    expect(el?.getAttribute("aria-label")).toBe(`Repository color: ${repoColorLabel(color)}`);
    expect((el as HTMLElement).style.background).toBe(repoColorToken(color));
    expect(el?.closest("button")).toBeNull();
  });

  it("shows the chosen color of the repository", () => {
    const space = spaceNodes(
      [
        {
          workspace: { space_id: "s1", label: "api", number: 1, agent_status: "idle" },
          rows: [],
          repo: { branch: "main", worktree: false, common_dir: "/r/.git" },
        },
      ],
      undefined,
      false,
      { "/r/.git": "amber" },
    )[0];
    expect(mark(space)?.getAttribute("data-repo-color")).toBe("amber");
  });

  it("gives a space outside git no mark", () => {
    expect(mark(spaces())).toBeNull();
  });
});
