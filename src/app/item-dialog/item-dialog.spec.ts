// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed, type ComponentFixture } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { lastToast } from "../../testing/toasts";
import { RemoteSpaces } from "../core/remote-spaces";
import { SpaceActions } from "../core/space-actions";
import { StartGate } from "../core/start-gate";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE } from "../core/ui-state";
import { expectFocusInside, focusOpener, press } from "../ui/dialog-shell/dialog-contract";
import { ItemDialog } from "./item-dialog";
import { ItemOpener, type ItemPreview } from "./item-opener";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

const LINK = "poimen://task?repo=acme/app&issue=12&pr=34";
const TARGET = { repo: "acme/app", issue: 12, pr: 34 };
const PREVIEW: ItemPreview = {
  repo: "acme/app",
  issue: {
    number: 12,
    title: "Fix login",
    state: "OPEN",
    url: "https://github.com/acme/app/issues/12",
  },
  pull: { number: 34, title: "fix: login", state: "OPEN", branch: "fix/12-login" },
  reason: {
    author: "eve",
    text: "Handed over to a person by the partition dispatcher: <b>stuck</b>",
  },
  dir: "/src/app",
  label: "#12 Fix login",
  start: {
    agent: "claude",
    mode: "agent",
    argv: ["claude", "Take over issue #12"],
    command: "claude 'Take over issue #12'",
  },
  problems: [],
};
const ISSUE_ONLY: ItemPreview = { ...PREVIEW, pull: null };
const SPACE = {
  label: "#12 Fix login",
  decision: null,
  command: "claude 'Take over issue #12'",
  issue: { number: 12, url: "https://github.com/acme/app/issues/12" },
  start: true,
};

describe("the dialog of an item link", () => {
  let fixture: ComponentFixture<ItemDialog>;
  let items: ItemOpener;
  let root: HTMLElement;

  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  beforeEach(async () => {
    TestBed.resetTestingModule();
    tauri.reset();
    tauri.answer("snapshot", () => ({ spaces: [], tabs: [], terminals: [] }));
    tauri.answer("item_link_parse", () => TARGET);
    tauri.answer("item_preview", () => PREVIEW);
    tauri.answer("pr_worktree", () => ({ path: "/wt/34", branch: "fix/12-login", created: true }));
    tauri.answer("worktree_branches", () => []);
    tauri.answer("task_worktree", () => ({ path: "/wt/12", branch: "fix/12-x", created: true }));
    tauri.answer("create_space", () => ({ space_id: "w2", created: true }));
    TestBed.configureTestingModule({
      providers: [
        { provide: UI_STORAGE, useValue: null },
        { provide: RemoteSpaces, useValue: { snapshot: signal({ spaces: [] }) } },
      ],
    });
    items = TestBed.inject(ItemOpener);
    fixture = TestBed.createComponent(ItemDialog);
    root = fixture.nativeElement as HTMLElement;
    await vi.waitFor(() => expect(commands()).toEqual(["item_link_take"]));
    tauri.invoke.mockClear();
  });

  const commands = () => tauri.invoke.mock.calls.map(([command]) => command);
  const button = (name: string) =>
    [...root.querySelectorAll("button")].find((b) => b.textContent?.trim() === name);

  async function open(preview: ItemPreview = PREVIEW): Promise<void> {
    tauri.answer("item_preview", () => preview);
    await items.openText(LINK);
    await fixture.whenStable();
  }

  async function clickOpen(): Promise<void> {
    button("Open")!.click();
    await vi.waitFor(() => expect(commands()).toContain("create_space"));
    await fixture.whenStable();
  }

  it("shows the item and has only read when it does", async () => {
    await open();
    const text = root.textContent!.replace(/\s+/g, " ");
    expect(text).toContain("acme/app");
    expect(text).toContain("#12 Fix login (open)");
    expect(text).toContain("#34 fix: login (open), branch fix/12-login");
    expect(text).toContain("/src/app");
    expect(text).toContain("Agentclaude");
    expect(text).toContain("written by eve");
    // Plain text: the markup of the comment is not rendered.
    expect(root.querySelector(".reason")!.textContent).toBe(
      "Handed over to a person by the partition dispatcher: <b>stuck</b>",
    );
    expect(commands()).toEqual(["item_link_parse", "item_preview"]);
    expect(tauri.calls("item_preview")).toEqual([{ target: TARGET }]);
  });

  it("puts the focus on Cancel, which starts nothing and gives the focus back", async () => {
    const opener = focusOpener();
    await open();
    expect(document.activeElement).toBe(button("Cancel"));
    press("Enter");
    press("Escape");
    await fixture.whenStable();
    expect(root.querySelector("dialog")).toBeNull();
    expect(document.activeElement).toBe(opener);
    expect(commands()).toEqual(["item_link_parse", "item_preview"]);
  });

  it("says that no reason was found", async () => {
    await open({ ...PREVIEW, reason: null });
    expect(root.textContent).toContain("No reason for the handover was found");
  });

  it("opens the worktree of the pull request and starts the agent in its space", async () => {
    await open();
    await clickOpen();
    expect(root.querySelector("dialog")).toBeNull();
    expect(tauri.calls("pr_worktree")).toEqual([
      { repoDir: "/src/app", nr: 34, headRef: "fix/12-login" },
    ]);
    expect(tauri.calls("create_space")).toEqual([
      { ...SPACE, cwd: "/wt/34", env: { POIMEN_ISSUE: "12", POIMEN_BRANCH: "fix/12-login" } },
    ]);
    expect(commands()).not.toContain("task_worktree");
  });

  it("creates the task worktree of an issue without a pull request", async () => {
    await open(ISSUE_ONLY);
    await clickOpen();
    expect(tauri.calls("task_worktree")).toEqual([
      {
        repoDir: "/src/app",
        issue: { nr: 12, title: "Fix login", url: "https://github.com/acme/app/issues/12" },
        mode: "agent",
      },
    ]);
    expect(tauri.calls("create_space")).toMatchObject([{ cwd: "/wt/12" }]);
    expect(commands()).not.toContain("pr_worktree");
  });

  it("takes the task worktree an issue has", async () => {
    tauri.answer("worktree_branches", () => [
      { path: "/wt/120", branch: "fix/120-other" },
      { path: "/wt/old", branch: "feat/12-login" },
    ]);
    await open(ISSUE_ONLY);
    await clickOpen();
    expect(tauri.calls("create_space")).toMatchObject([{ cwd: "/wt/old" }]);
    expect(commands()).not.toContain("task_worktree");
  });

  it("starts no second agent in a space that exists", async () => {
    tauri.answer("create_space", () => ({ space_id: "w1", created: false }));
    await open();
    await clickOpen();
    expect(TestBed.inject(SpaceActions).warning()).toBe(`Opened the existing space "w1".`);
    expect(commands()).not.toContain("agent_start");
    expect(commands()).not.toContain("terminal_create");
  });

  it("asks the start gate before the worktree and stops at a no", async () => {
    tauri.answer("limits_start_gate", () => "Claude 5h at 86 %");
    await open();
    button("Open")!.click();
    const gate = TestBed.inject(StartGate);
    await vi.waitFor(() => expect(gate.current()).not.toBeNull());
    gate.current()!.answer(false);
    await fixture.whenStable();
    expect(tauri.calls("limits_start_gate")).toMatchObject([{ program: "claude" }]);
    expect(commands()).not.toContain("pr_worktree");
    expect(commands()).not.toContain("create_space");
  });

  it("keeps the agent for the answer to the trust question", async () => {
    const trust = { root: "/wt/34", files: [], hash: "h", commands: [] };
    tauri.answer("create_space", (args) =>
      args?.["decision"]
        ? { space_id: "w2", created: true }
        : { space_id: "", created: false, trust },
    );
    await open();
    await clickOpen();
    expect(lastToast()).toBeNull();
    await TestBed.inject(SpaceActions).answerTrust("without");
    expect(tauri.calls("create_space")[1]).toMatchObject({
      decision: { kind: "without" },
      command: "claude 'Take over issue #12'",
    });
  });

  it("names the failed step and creates no space after a failed worktree", async () => {
    tauri.answer("pr_worktree", () => {
      throw new Error("no such ref");
    });
    await open();
    button("Open")!.click();
    await vi.waitFor(() => expect(lastToast()).toBe("Open item: git worktree failed: no such ref"));
    expect(commands()).not.toContain("create_space");
  });

  it("shows every problem and offers no Open", async () => {
    await open({ ...PREVIEW, problems: ["Issue #12 is closed.", "There is no clone."] });
    expect(root.textContent).toContain("Issue #12 is closed.");
    expect(root.textContent).toContain("There is no clone.");
    expect(button("Open")).toBeUndefined();
    await items.confirm();
    expect(commands()).toEqual(["item_link_parse", "item_preview"]);
  });

  it("shows why GitHub did not answer, starts nothing and reads again on request", async () => {
    tauri.answer("item_preview", () => {
      // The shape of a rejected Tauri command.
      // oxlint-disable-next-line no-throw-literal, typescript/only-throw-error
      throw { kind: "offline" };
    });
    await items.openText(LINK);
    await fixture.whenStable();
    expect(root.textContent).toContain("GitHub is not reachable");
    expect(button("Open")).toBeUndefined();
    tauri.answer("item_preview", () => PREVIEW);
    button("Try again")!.click();
    await vi.waitFor(() => expect(button("Open")).toBeDefined());
  });

  it("leaves the open dialog as it is when a second link comes, with a notice", async () => {
    await open();
    await items.openText("poimen://task?repo=acme/other&issue=1");
    await fixture.whenStable();
    expect(lastToast()).toBe("An item from a link is already open. Close it first.");
    expect(root.textContent).toContain("#12 Fix login");
    expect(tauri.calls("item_link_parse")).toHaveLength(1);
  });

  describe("a link of the system", () => {
    /** The backend with `link` waiting: it gives it once. */
    function waiting(link: string): void {
      let pending: string | null = link;
      tauri.answer("item_link_take", () => {
        const text = pending;
        pending = null;
        return text;
      });
    }

    it("opens the dialog when it comes while the app runs", async () => {
      waiting(LINK);
      tauri.emit("item-link", null);
      await vi.waitFor(() => expect(button("Open")).toBeDefined());
      expect(tauri.calls("item_link_parse")).toEqual([{ text: LINK }]);
      expect(commands()).toEqual(["item_link_take", "item_link_parse", "item_preview"]);
    });

    it("opens the dialog once when it started the app", async () => {
      fixture.destroy();
      waiting(LINK);
      fixture = TestBed.createComponent(ItemDialog);
      root = fixture.nativeElement as HTMLElement;
      await vi.waitFor(() => expect(button("Open")).toBeDefined());
      // The event of the same link arrives late.
      tauri.emit("item-link", null);
      await vi.waitFor(() => expect(tauri.calls("item_link_take")).toHaveLength(2));
      await fixture.whenStable();
      expect(tauri.calls("item_link_parse")).toEqual([{ text: LINK }]);
      expect(lastToast()).toBeNull();
    });

    it("is refused with the reason in a notice and nothing else", async () => {
      tauri.answer("item_link_parse", () => {
        // oxlint-disable-next-line no-throw-literal, typescript/only-throw-error
        throw "the link has no repo";
      });
      waiting("poimen://task");
      tauri.emit("item-link", null);
      await vi.waitFor(() => expect(lastToast()).toBe("Link not opened: the link has no repo"));
      await fixture.whenStable();
      expect(root.querySelector("dialog")).toBeNull();
      expect(commands()).toEqual(["item_link_take", "item_link_parse"]);
    });
  });

  it("drops the answer for a dialog that was cancelled", async () => {
    let answer!: (preview: ItemPreview) => void;
    tauri.answer("item_preview", () => new Promise((resolve) => (answer = resolve)));
    const opened = items.openText(LINK);
    await vi.waitFor(() => expect(commands()).toContain("item_preview"));
    items.cancel();
    answer(PREVIEW);
    await opened;
    expect(items.view()).toBeNull();
  });

  it("asks for the link, keeps a refused one with the reason and shows a valid one", async () => {
    focusOpener();
    items.ask();
    await fixture.whenStable();
    expectFocusInside(root);
    const field = root.querySelector<HTMLInputElement>("input")!;
    expect(document.activeElement).toBe(field);
    tauri.answer("item_link_parse", () => {
      // oxlint-disable-next-line no-throw-literal, typescript/only-throw-error
      throw "the link has no repo";
    });
    field.value = "poimen://task";
    field.dispatchEvent(new Event("input"));
    press("Enter");
    await vi.waitFor(() => expect(root.textContent).toContain("the link has no repo"));
    expect(field.value).toBe("poimen://task");
    expect(commands()).toEqual(["item_link_parse"]);

    tauri.answer("item_link_parse", () => TARGET);
    press("Enter");
    await vi.waitFor(() => expect(button("Open")).toBeDefined());
    expect(document.activeElement).toBe(button("Cancel"));
  });
});
