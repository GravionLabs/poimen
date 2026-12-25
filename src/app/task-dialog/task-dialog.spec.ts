// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { Machines } from "../core/machines";
import { tauri } from "../core/tauri.mock";
import { TaskDialog } from "./task-dialog";
import { expectFocusInside, focusOpener, press } from "../ui/dialog-shell/dialog-contract";
import { TaskPicker, filterIssues, markers, type PickIssue, type TaskChoice } from "./task-picker";
import { choose, optionLabels, shown } from "../../testing/select";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

function issue(number: number, title: string, over: Partial<PickIssue> = {}): PickIssue {
  return {
    number,
    title,
    level: null,
    labels: [],
    assignees: [],
    url: `https://github.com/o/r/issues/${number}`,
    ...over,
  };
}

const ISSUES = [
  issue(12, "Add picker", {
    level: "pbi",
    labels: ["pbi", "needs-refinement"],
    assignees: ["octo"],
  }),
  issue(10, "Tasks epic", { level: "epic", labels: ["epic"] }),
  issue(7, "Crash on start", {
    level: "bug",
    labels: ["bug", "needs-decision"],
  }),
  issue(3, "Typo"),
];
const MODES = {
  modes: [
    {
      name: "agent",
      worktree: true,
      harness: null,
      model: null,
      prompt: null,
      command: null,
      branch: "b",
      cleanup: null,
    },
    {
      name: "plain",
      worktree: false,
      harness: null,
      model: null,
      prompt: null,
      command: ["sh"],
      branch: "b",
      cleanup: null,
    },
  ],
  worktreeDir: "..",
};

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
    teardown: { destroyAfterEach: true },
  });
});

async function setup(
  issuesAnswer: () => unknown = () => ISSUES,
  before: () => Promise<void> = async () => {},
) {
  tauri.reset();
  tauri.answer("task_issues", issuesAnswer);
  tauri.answer("azure_work_items", () => ({ projects: [] }));
  tauri.answer("get_task_modes", () => MODES);
  TestBed.resetTestingModule();
  TestBed.overrideComponent(TaskDialog, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/task-dialog/task-dialog.html", "utf8"),
    },
  });
  const picker = TestBed.inject(TaskPicker);
  const fixture = TestBed.createComponent(TaskDialog);
  const root = fixture.nativeElement as HTMLElement;
  const settle = async () => {
    for (let i = 0; i < 3; i++) {
      fixture.detectChanges();
      await fixture.whenStable();
    }
  };
  await before();
  let result: TaskChoice | null | undefined;
  const opened = picker.open("/work/app").then((c) => (result = c));
  await vi.waitFor(() => expect(picker.loading()).toBe(false));
  await settle();
  const key = async (k: string, target?: Element) => {
    (target ?? root.querySelector(".picker")!).dispatchEvent(
      new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }),
    );
    await settle();
  };
  const type = async (text: string) => {
    const input = root.querySelector<HTMLInputElement>("input")!;
    input.value = text;
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await settle();
  };
  const rows = () => [...root.querySelectorAll(".issue")].map((r) => r.textContent!.trim());
  return {
    picker,
    root,
    key,
    type,
    rows,
    opened,
    result: () => result,
    settle,
  };
}

describe("filterIssues and markers", () => {
  it("matches title, labels and the number with or without #", () => {
    expect(filterIssues(ISSUES, "crash", null).map((i) => i.number)).toEqual([7]);
    expect(filterIssues(ISSUES, "#12", null).map((i) => i.number)).toEqual([12]);
    expect(filterIssues(ISSUES, "needs-", null).map((i) => i.number)).toEqual([12, 7]);
    expect(filterIssues(ISSUES, "", "epic").map((i) => i.number)).toEqual([10]);
    expect(filterIssues(ISSUES, "zzz", null)).toEqual([]);
  });

  it("lists the needs markers and assignees", () => {
    expect(markers(ISSUES[0])).toEqual(["[needs-refinement]", "[@octo]"]);
    expect(markers(ISSUES[3])).toEqual([]);
  });
});

describe("TaskDialog", () => {
  beforeEach(() => tauri.reset());

  it("asks for the issues and modes of the directory and shows markers without hiding", async () => {
    const { rows } = await setup();
    expect(tauri.calls("task_issues")).toEqual([{ dir: "/work/app" }]);
    expect(tauri.calls("get_task_modes")).toEqual([{ dir: "/work/app" }]);
    expect(rows()).toHaveLength(4);
    expect(rows()[0]).toContain("[needs-refinement]");
    expect(rows()[0]).toContain("[@octo]");
    expect(rows()[2]).toContain("[needs-decision]");
  });

  it("filters by text and by level", async () => {
    const { rows, type, root, settle, picker } = await setup();
    await type("7");
    expect(rows()).toHaveLength(1);
    expect(rows()[0]).toContain("Crash on start");
    await type("");
    const levels = () => [...root.querySelectorAll<HTMLButtonElement>(".level")];
    const level = (name: string) => levels().find((b) => b.textContent!.trim() === name)!;
    expect(levels().map((b) => b.textContent!.trim())).toEqual([
      "epic",
      "feature",
      "task",
      "bug",
      "issue",
    ]);
    level("feature").click(); // none
    await settle();
    expect(rows()).toEqual([]);
    level("epic").click();
    await settle();
    expect(picker.level()).toBe("epic");
    expect(rows()).toHaveLength(1);
    const marked = () =>
      [...root.querySelectorAll(".level.app-filter-set")].map((b) => b.textContent!.trim());
    expect(marked()).toEqual(["epic"]);
    level("epic").click(); // off again
    await settle();
    expect(marked()).toEqual([]);
  });

  it("offers the leading labels of the repository as level filters", async () => {
    const { root } = await setup(undefined, async () =>
      tauri.answer("github_leading_labels", () => [
        { name: "goal", tone: "success" },
        { name: "story", tone: "primary" },
      ]),
    );
    expect(tauri.calls("github_leading_labels")).toEqual([{ dir: "/work/app" }]);
    const names = [...root.querySelectorAll(".level")].map((b) => b.textContent!.trim());
    expect(names).toEqual(["goal", "story"]);
  });

  it("moves with Up/Down (wrapping) and Enter returns issue and mode", async () => {
    const { key, opened, result } = await setup();
    await key("ArrowDown");
    await key("ArrowDown");
    await key("ArrowUp");
    await key("Enter");
    await opened;
    expect(result()).toEqual({
      number: 10,
      title: "Tasks epic",
      url: "https://github.com/o/r/issues/10",
      mode: "agent",
    });
  });

  it("wraps from the first row to the last with Up", async () => {
    const { key, opened, result } = await setup();
    await key("ArrowUp");
    await key("Enter");
    await opened;
    expect(result()?.number).toBe(3);
  });

  it("Tab switches the mode and Escape cancels", async () => {
    const { key, opened, result, root, picker } = await setup();
    await key("Tab");
    expect(picker.modeName()).toBe("plain");
    expect(root.querySelector(".mode")!.textContent).toContain("plain");
    await key("Escape");
    await opened;
    expect(result()).toBeNull();
    expect(root.querySelector(".dialog")).toBeNull();
  });

  it("a failed list shows the reason and still accepts a typed number", async () => {
    const { root, type, key, opened, result } = await setup(() => {
      throw { kind: "not-logged-in" };
    });
    expect(root.querySelector(".error")!.textContent).toContain("gh auth login");
    await type("#42");
    expect(root.textContent).toContain("Enter picks issue #42");
    await key("Enter");
    await opened;
    expect(result()).toEqual({
      number: 42,
      title: null,
      url: null,
      mode: "agent",
    });
  });

  it("Enter without a match or number returns nothing", async () => {
    const { type, key, picker } = await setup();
    await type("zzz");
    await key("Enter");
    expect(picker.isOpen()).toBe(true);
  });

  it("a number that a listed issue has is not offered as typed", async () => {
    const { picker, type } = await setup();
    await type("12");
    expect(picker.typedNumber()).toBeNull();
  });
});

describe("TaskDialog machine selector", () => {
  const machines = [
    { name: "dev", ssh: "me@dev", state: "connected", serverVersion: "1" },
    { name: "off", ssh: "me@off", state: "offline", error: "x" },
  ];

  async function open() {
    return setup(undefined, async () => {
      tauri.answer("list_machines", () => machines);
      await TestBed.inject(Machines).refresh();
    });
  }

  it("offers this Mac and the connected machines only, and returns the choice's machine", async () => {
    const { picker, root, settle, opened } = await open();
    const machine = root.querySelector("hx-select")!;
    expect(await optionLabels(machine, settle)).toEqual(["This Mac", "dev"]);
    await choose(machine, "dev", settle);
    expect(picker.machine()).toBe("dev");
    expect(shown(machine)).toBe("dev");
    picker.confirm();
    expect(await opened).toMatchObject({ number: 12, machine: "dev" });
  });

  it("remembers the machine per repository and offers it again", async () => {
    const first = await open();
    first.picker.setMachine("dev");
    first.picker.confirm();
    await first.opened;
    const again = first.picker;
    void again.open("/work/app");
    expect(again.machine()).toBe("dev");
    void again.open("/work/other");
    expect(again.machine()).toBeNull();
    again.cancel();
  });

  it("this Mac is the choice without a machine, and an offline machine cannot be picked", async () => {
    const { picker, opened } = await open();
    picker.setMachine("off");
    expect(picker.machine()).toBeNull();
    picker.confirm();
    expect((await opened)?.machine).toBeUndefined();
  });

  it("takes the focus in the filter field, Escape cancels and the focus goes back", async () => {
    const opener = focusOpener();
    const { root, opened, result, settle } = await setup();
    expectFocusInside(root);
    expect(document.activeElement?.getAttribute("aria-label")).toBe("Filter issues");
    press("Escape");
    await opened;
    expect(result()).toBeNull();
    await settle();
    expect(document.activeElement).toBe(opener);
  });

  it("Enter picks without a click first", async () => {
    const { opened, result } = await setup();
    press("Enter");
    await opened;
    expect(result()?.number).toBeTypeOf("number");
  });
});

describe("TaskDialog with work items", () => {
  const ITEM_URL = "https://dev.azure.com/acme/Web/_workitems/edit/";
  const item = (id: number, type: string, title: string, state: string, assignee?: string) => ({
    id,
    type,
    title,
    state,
    assignee: assignee ?? null,
    parent: null,
    mine: false,
    url: `${ITEM_URL}${id}`,
  });
  const ITEMS = [
    item(31, "User Story", "Add login", "Active", "Ada"),
    item(32, "Bug", "Crash", "New"),
    item(33, "User Story", "Add logout", "New"),
  ];
  const project = (over: object) => ({
    project: "acme/Web",
    repos: ["acme/Web/site"],
    itemUrl: ITEM_URL,
    ...over,
  });
  const LIST = project({ status: "ok", items: ITEMS, truncated: false });
  const noIssues = () => {
    throw { kind: "other", message: "no GitHub repository" };
  };

  async function open(answer: object = LIST) {
    return setup(noIssues, async () => {
      tauri.answer("azure_work_items", () => ({ projects: [answer] }));
      tauri.answer("list_machines", () => [
        { name: "dev", ssh: "me@dev", state: "connected", serverVersion: "1" },
      ]);
      await TestBed.inject(Machines).refresh();
    });
  }
  const text = (root: HTMLElement, selector: string) =>
    root.querySelector(selector)?.textContent?.trim().replace(/\s+/g, " ");
  const levels = (root: HTMLElement) =>
    [...root.querySelectorAll(".level")].map((b) => b.textContent!.trim());
  const cells = (root: HTMLElement) =>
    [...root.querySelectorAll(".issue")].map((r) =>
      [...r.querySelectorAll("span")].map((s) => s.textContent!.trim()),
    );

  it("lists the work items with their texts, types as levels and no machine select", async () => {
    const { root } = await open();
    expect(tauri.calls("azure_work_items")).toEqual([{ dirs: ["/work/app"] }]);
    expect(cells(root)).toEqual([
      ["#31", "User Story", "Add login", "Active", "[@Ada]"],
      ["#32", "Bug", "Crash", "New"],
      ["#33", "User Story", "Add logout", "New"],
    ]);
    expect(levels(root)).toEqual(["User Story", "Bug"]);
    expect(root.textContent).toContain("Pick a work item");
    expect(root.querySelector("input")!.getAttribute("aria-label")).toBe("Filter work items");
    expect(root.querySelector("ul")!.getAttribute("aria-label")).toBe("Open work items");
    expect(root.querySelector(".error")).toBeNull();
    expect(root.querySelector(".notice")).toBeNull();
    expect(root.querySelector("hx-select")).toBeNull();
  });

  it("filters by id, title, state and type", async () => {
    const { root, type, settle } = await open();
    const ids = () => cells(root).map((c) => c[0]);
    await type("32");
    expect(ids()).toEqual(["#32"]);
    await type("logout");
    expect(ids()).toEqual(["#33"]);
    await type("active");
    expect(ids()).toEqual(["#31"]);
    await type("zzz");
    expect(text(root, ".hint")).toBe("No matching open work item.");
    await type("");
    [...root.querySelectorAll<HTMLButtonElement>(".level")][1].click();
    await settle();
    expect(ids()).toEqual(["#32"]);
  });

  it("picks a work item with Tab and Enter, without the remembered machine", async () => {
    const { picker, key, opened, result } = await open();
    picker.setMachine("dev");
    await key("ArrowDown");
    await key("Tab");
    await key("Enter");
    await opened;
    expect(result()).toStrictEqual({
      number: 32,
      title: "Crash",
      url: "https://dev.azure.com/acme/Web/_workitems/edit/32",
      mode: "plain",
    });
  });

  it("highlights a preselected id", async () => {
    const { picker } = await open();
    void picker.open("/work/app", 33);
    await vi.waitFor(() => expect(picker.loading()).toBe(false));
    expect(picker.activeIssue()?.number).toBe(33);
    picker.cancel();
  });

  it("a typed id has the address of the project", async () => {
    const { root, type, key, opened, result } = await open();
    await type("#99");
    expect(text(root, ".typed")).toBe("Enter picks work item #99.");
    await key("Enter");
    await opened;
    expect(result()).toStrictEqual({
      number: 99,
      title: null,
      url: "https://dev.azure.com/acme/Web/_workitems/edit/99",
      mode: "agent",
    });
  });

  it.each([
    [
      project({
        status: "error",
        error: { kind: "not-logged-in" },
        message: "Run: az login",
      }),
      "Run: az login You can still type a work item id.",
    ],
    [
      project({ status: "no-iteration", team: "Web Team" }),
      "The team Web Team has no current iteration. Set one for the team in Azure DevOps. You can still type a work item id.",
    ],
  ])("says why the list is missing and takes a typed id (%#)", async (answer, notice) => {
    const { root, type, key, opened, result } = await open(answer);
    expect(text(root, ".notice")).toBe(notice);
    expect(root.textContent).not.toContain("No matching");
    expect(levels(root)).toEqual([]);
    await type("7");
    await key("Enter");
    await opened;
    expect(result()?.url).toBe("https://dev.azure.com/acme/Web/_workitems/edit/7");
  });

  it("says that a list is cut", async () => {
    const { root, type } = await open(project({ status: "ok", items: ITEMS, truncated: true }));
    expect(text(root, ".notice")).toBe(
      "Only the first 200 work items are listed. You can still type the id of another one.",
    );
    await type("zzz");
    expect(text(root, ".hint")).toBe("No matching open work item.");
  });

  it("shows the issues when the work item read fails", async () => {
    const { rows, root, picker } = await setup(undefined, async () =>
      tauri.answer("azure_work_items", () => {
        throw "boom";
      }),
    );
    expect(rows()).toHaveLength(4);
    expect(picker.loading()).toBe(false);
    expect(root.textContent).toContain("Pick an issue");
  });

  it("Enter while the list loads picks nothing, and a late answer changes nothing", async () => {
    const { picker } = await setup();
    let answer!: (value: unknown) => void;
    tauri.answer("azure_work_items", () => new Promise((r) => (answer = r)));
    void picker.open("/work/azure");
    picker.setQuery("5");
    picker.confirm();
    expect(picker.isOpen()).toBe(true);
    const late = answer;
    tauri.answer("azure_work_items", () => ({ projects: [] }));
    void picker.open("/work/app");
    await vi.waitFor(() => expect(picker.loading()).toBe(false));
    late({ projects: [LIST] });
    await new Promise((r) => queueMicrotask(() => r(null)));
    await Promise.resolve();
    expect(picker.kind()).toBe("issue");
    expect(picker.issues().map((i) => i.number)).toEqual([12, 10, 7, 3]);
    picker.cancel();
  });
});
