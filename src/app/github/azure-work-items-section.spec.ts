// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { tauri } from "../core/tauri.mock";
import { workItemRows, type ProjectItems, type WorkItem } from "./azure-work-items";
import { AgentActions } from "./agent-actions";
import { AgentRuns } from "./agent-runs";
import { AZURE_WORK_ITEM_SUFFIX, azureSuffix } from "./azure-targets";
import { AzureWorkItemsSection } from "./azure-work-items-section";
import { EditorTabs } from "../core/editor-tabs";
import { GithubFilter } from "./github-filter";
import { GithubIssues } from "./issues";

const opener = vi.hoisted(() => ({ openUrl: vi.fn() }));
vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));
vi.mock("@tauri-apps/plugin-opener", () => opener);
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

const URL = "https://dev.azure.com/acme/Web/_workitems/edit/";

function item(id: number, over: Partial<WorkItem> = {}): WorkItem {
  return {
    id,
    type: "Task",
    title: `item ${id}`,
    state: "Active",
    assignee: null,
    parent: null,
    mine: false,
    url: `${URL}${id}`,
    ...over,
  };
}

const WEB: ProjectItems = {
  project: "acme/Web",
  itemUrl: "https://dev.azure.com/acme/Web/_workitems/edit/",
  repos: ["acme/Web/site"],
  roots: ["/src/site"],
  status: "ok",
  truncated: false,
  items: [
    item(3, { parent: 1, mine: true, assignee: "Me" }),
    item(1, { type: "Feature" }),
    item(2, { parent: 99, title: "orphan" }),
  ],
};

async function render(projects: ProjectItems[]) {
  tauri.answer("azure_work_items", () => ({ projects }));
  TestBed.overrideComponent(AzureWorkItemsSection, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/github/azure-work-items-section.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(AzureWorkItemsSection);
  const settle = async () => {
    await fixture.whenStable();
    fixture.detectChanges();
  };
  await settle();
  const el: HTMLElement = fixture.nativeElement;
  const all = (id: string) => [...el.querySelectorAll<HTMLElement>(`[data-testid=${id}]`)];
  const titles = () => all("work-item").map((b) => b.querySelector(".title")!.textContent);
  return { el, all, titles, settle };
}

describe("Azure DevOps work items", () => {
  beforeEach(() => {
    tauri.reset();
    opener.openUrl.mockClear();
    localStorage.clear();
    TestBed.resetTestingModule();
  });
  afterEach(() => TestBed.resetTestingModule());

  it("nests by parent; an unknown parent makes a root and a cycle ends", () => {
    const rows = (items: WorkItem[]) => workItemRows(items).map((r) => [r.item.id, r.depth]);
    expect(rows(WEB.status === "ok" ? WEB.items : [])).toEqual([
      [1, 0],
      [3, 1],
      [2, 0],
    ]);
    expect(rows([item(1, { parent: 2 }), item(2, { parent: 1 })])).toEqual([
      [1, 0],
      [2, 1],
    ]);
    expect(rows([item(5, { parent: 5 })])).toEqual([[5, 0]]);
  });

  it("filters by assigned to me, text and repository", async () => {
    const { el, all, titles, settle } = await render([WEB]);
    expect(titles()).toEqual(["item 1", "item 3", "orphan"]);

    el.querySelector<HTMLInputElement>("[data-testid=work-items-mine]")!.click();
    await settle();
    // The parent of my item stays.
    expect(titles()).toEqual(["item 1", "item 3"]);
    el.querySelector<HTMLInputElement>("[data-testid=work-items-mine]")!.click();

    TestBed.inject(GithubIssues).text.set("orph");
    await settle();
    expect(titles()).toEqual(["orphan"]);
    TestBed.inject(GithubIssues).text.set("");

    TestBed.inject(GithubFilter).repo.set("acme/Web/other");
    await settle();
    expect(all("work-item")).toEqual([]);
    TestBed.inject(GithubFilter).repo.set("acme/Web/site");
    await settle();
    expect(all("work-item")).toHaveLength(3);
  });

  it("ignores case in the repository filter", async () => {
    const { all, settle } = await render([WEB]);
    TestBed.inject(GithubFilter).repo.set("acme/web/Site");
    await settle();
    expect(all("work-item")).toHaveLength(3);
  });

  it("opens an item again with a second click and with Enter", async () => {
    const { el, all, settle } = await render([WEB]);
    all("work-item")[1].click();
    await settle();
    all("work-item")[1].click();
    el.querySelector("[role=treeitem][data-key='2']")!.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Enter", bubbles: true }),
    );
    expect(opener.openUrl.mock.calls).toEqual([[`${URL}3`], [`${URL}3`], [`${URL}2`]]);
  });

  it("opens an item in the browser and only Azure DevOps links", async () => {
    const { all } = await render([
      {
        ...WEB,
        status: "ok",
        items: [item(1), item(2, { url: "https://evil.example/2" })],
      },
    ]);
    for (const button of all("work-item")) button.click();
    expect(opener.openUrl.mock.calls).toEqual([[`${URL}1`]]);
  });

  it("says when a list is cut, empty or without a current iteration", async () => {
    const { all } = await render([
      { ...WEB, status: "ok", truncated: true },
      {
        project: "acme/Empty",
        repos: [],
        roots: [],
        itemUrl: "",
        status: "ok",
        items: [],
        truncated: false,
      },
      {
        project: "acme/Ops",
        repos: [],
        roots: [],
        itemUrl: "",
        status: "no-iteration",
        team: "Ops Team",
      },
    ]);
    expect(all("work-items-truncated")).toHaveLength(1);
    expect(all("work-items-empty")[0].textContent).toContain("no open work items");
    expect(all("work-items-no-iteration")[0].textContent).toContain(
      "Ops Team has no current iteration",
    );
  });

  it("says once when the filters leave no group, and keeps the cut note", async () => {
    const { all, settle } = await render([
      { ...WEB, status: "ok", truncated: true },
      { ...WEB, project: "acme/Ops", status: "ok", truncated: false },
    ]);
    expect(all("work-items-empty")).toEqual([]);

    TestBed.inject(GithubIssues).text.set("nothing like it");
    await settle();
    expect(all("work-items-empty")).toHaveLength(1);
    expect(all("work-items-empty")[0].textContent).toContain("No work items match");
    expect(all("work-items-truncated").map((e) => e.textContent?.trim())).toEqual([
      "Only the first 200 work items of acme/Web were searched.",
    ]);

    TestBed.inject(GithubIssues).text.set("");
    TestBed.inject(GithubFilter).repo.set("acme/Web/other");
    await settle();
    expect(all("work-items-empty")).toHaveLength(1);
    expect(all("work-items-truncated")).toEqual([]);
  });

  it("shows a setup error once and nothing without a project", async () => {
    const failed = (project: string): ProjectItems => ({
      project,
      repos: [],
      roots: [],
      itemUrl: "",
      status: "error",
      error: { kind: "not-logged-in" },
      message: "Run: az login",
    });
    const { all } = await render([failed("acme/A"), failed("acme/B")]);
    expect(all("work-items-error").map((e) => e.textContent?.trim())).toEqual(["Run: az login"]);
    expect(all("work-items-empty")).toEqual([]);

    TestBed.resetTestingModule();
    expect((await render([])).el.textContent?.trim()).toBe("");
  });

  const menuButtons = (all: (id: string) => HTMLElement[]) =>
    all("work-item-menu") as HTMLButtonElement[];
  const menuTargets = () => TestBed.inject(AgentActions).menu()?.targets;
  const rightClick = (el: HTMLElement) => {
    const event = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
    el.dispatchEvent(event);
    return event;
  };

  it("opens the menu from the button and the context menu without opening the browser", async () => {
    const { el, all, settle } = await render([WEB]);
    const button = menuButtons(all)[1];
    expect(button.getAttribute("aria-label")).toBe("Actions for work item #3");
    expect(button.disabled).toBe(false);
    const selected = () => el.querySelectorAll("[aria-selected=true]").length;

    button.click();
    for (const key of ["Enter", " "]) {
      button.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true }));
    }
    await settle();
    expect(menuTargets()).toEqual([
      expect.objectContaining({
        kind: "issue",
        repo: "acme/Web",
        root: "/src/site",
        number: 3,
        title: "item 3",
        url: `${URL}3`,
        level: "Task",
        labels: [],
        hasChildren: false,
        state: "open",
        azure: true,
      }),
    ]);

    TestBed.inject(AgentActions).closeMenu();
    expect(rightClick(all("work-item")[0]).defaultPrevented).toBe(true);
    expect(menuTargets()?.[0]).toMatchObject({ number: 1, level: "Feature", hasChildren: true });
    expect(opener.openUrl).not.toHaveBeenCalled();
    expect(selected()).toBe(0);
  });

  it("counts a child of the project's list even when the filter hides it", async () => {
    const { all, settle } = await render([
      { ...WEB, status: "ok", truncated: false, items: [item(1), item(3, { parent: 1 })] },
    ]);
    TestBed.inject(GithubIssues).text.set("item 1");
    await settle();
    expect(all("work-item")).toHaveLength(1);
    menuButtons(all)[0].click();
    expect(menuTargets()?.[0].hasChildren).toBe(true);
  });

  it("runs in the filtered repository, else the only one, else nowhere", async () => {
    const { all, settle } = await render([
      {
        ...WEB,
        status: "ok",
        truncated: false,
        repos: ["acme/Web/site", "acme/Web/api"],
        roots: ["/src/site", "/src/api"],
      },
    ]);
    const button = menuButtons(all)[0];
    expect(button.disabled).toBe(true);
    button.dispatchEvent(new MouseEvent("mouseenter"));
    await settle();
    expect(document.body.textContent).toContain(
      "Choose a repository in the filter: the project has several.",
    );
    button.dispatchEvent(new MouseEvent("mouseleave"));
    expect(rightClick(all("work-item")[0]).defaultPrevented).toBe(true);
    expect(menuTargets()).toBeUndefined();

    TestBed.inject(GithubFilter).repo.set("acme/web/API");
    await settle();
    expect(menuButtons(all)[0].disabled).toBe(false);
    menuButtons(all)[0].click();
    expect(menuTargets()?.[0].root).toBe("/src/api");
    expect(opener.openUrl).not.toHaveBeenCalled();
  });

  it("shows the badge of the run on the item, not of a pull request with its number", async () => {
    const { all, settle } = await render([WEB]);
    const runs = TestBed.inject(AgentRuns);
    const run = { actionId: "plan", label: "Plan" };
    runs.add({ ...run, paneId: "pr", repo: "acme/Web/site", numbers: [1] });
    runs.observe(new Map([["pr", "working"]]));
    await settle();
    expect(all("run-badge")).toEqual([]);

    runs.add({ ...run, paneId: "wi", repo: "acme/Web", numbers: [1] });
    runs.observe(
      new Map([
        ["pr", "working"],
        ["wi", "working"],
      ]),
    );
    await settle();
    expect(all("run-badge").map((b) => b.textContent!.trim())).toEqual(["Plan running"]);

    const open = vi.spyOn(TestBed.inject(EditorTabs), "open").mockImplementation(() => {});
    all("run-badge")[0].click();
    all("run-badge")[0].dispatchEvent(
      new KeyboardEvent("keydown", { key: "Enter", bubbles: true }),
    );
    expect(open).toHaveBeenCalledWith("wi");
    expect(opener.openUrl).not.toHaveBeenCalled();
  });

  it("gives a work item the data note and a pull request its own", () => {
    expect(azureSuffix(false, "issue")).toBe(AZURE_WORK_ITEM_SUFFIX);
    expect(azureSuffix(false)).not.toBe(AZURE_WORK_ITEM_SUFFIX);
  });
});
