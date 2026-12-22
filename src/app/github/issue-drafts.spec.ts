// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE } from "../core/ui-state";
import { GithubIssues, type IssueDetail } from "./issues";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

const detail = (number: number): IssueDetail => ({
  number,
  title: `title ${number}`,
  url: `https://github.com/o/n/issues/${number}`,
  body: `body ${number}`,
  state: "OPEN",
  stateReason: null,
  author: "jk",
  labels: [],
  assignees: [],
  milestone: null,
  parent: null,
  subIssues: [],
  pullRequests: [],
  viewerCanUpdate: true,
  assignableUsers: [],
});

describe("issue drafts", () => {
  let issues: GithubIssues;
  /** Bodies on GitHub that differ from `detail()`. */
  let bodies: Record<number, string>;

  beforeEach(async () => {
    tauri.reset();
    TestBed.resetTestingModule();
    TestBed.configureTestingModule({ providers: [{ provide: UI_STORAGE, useValue: null }] });
    bodies = {};
    tauri.answer("github_issues", () => [
      { root: "/src/n", repo: "o/n", status: "ok", truncated: false, issues: [] },
    ]);
    tauri.answer("github_issue_detail", (args) => {
      const number = args?.["number"] as number;
      return { ...detail(number), body: bodies[number] ?? `body ${number}` };
    });
    tauri.answer("github_issue_edit", () => ({ status: "saved" }));
    issues = TestBed.inject(GithubIssues);
    await issues.load();
    await issues.openDetail("o/n", 1);
  });

  /** Holds the next writes back until the returned function answers them. */
  function holdWrites(): (answer: unknown) => void {
    let finish!: (answer: unknown) => void;
    tauri.answer("github_issue_edit", () => new Promise((resolve) => (finish = resolve)));
    return (answer) => finish(answer);
  }

  const lastEdit = () => (tauri.calls("github_issue_edit").at(-1) as { edit: unknown }).edit;

  it("keeps the drafts of an issue while another one is open", async () => {
    issues.startTitle();
    issues.typeTitle("my title");
    issues.startBody();
    issues.typeBody("my body");

    await issues.openDetail("o/n", 2);
    expect([issues.titleDraft(), issues.bodyDraft()]).toEqual([null, null]);
    expect(issues.hasDraft()).toBe(false);

    bodies[1] = "changed on GitHub";
    await issues.openDetail("o/n", 1);
    expect([issues.titleDraft(), issues.bodyDraft()]).toEqual(["my title", "my body"]);
    expect(issues.hasDraft()).toBe(true);
    await issues.saveBody();
    expect(lastEdit()).toEqual({ body: "my body", expectedBody: "body 1", overwrite: false });
  });

  it("keeps a draft when the pane is closed, until it is cancelled", async () => {
    issues.startBody();
    issues.typeBody("my body");
    issues.closeDetail();
    await issues.openDetail("o/n", 1);
    expect(issues.bodyDraft()).toBe("my body");

    issues.cancelBody();
    await issues.openDetail("o/n", 2);
    await issues.openDetail("o/n", 1);
    expect(issues.bodyDraft()).toBeNull();
  });

  it("does not keep a field that was opened and not changed", async () => {
    issues.startTitle();
    issues.startBody();
    await issues.openDetail("o/n", 2);
    await issues.openDetail("o/n", 1);
    expect([issues.titleDraft(), issues.bodyDraft()]).toEqual([null, null]);
  });

  it.each(["title", "body"] as const)(
    "a late save of a %s clears the draft of its own issue only",
    async (field) => {
      const start = () => (field === "title" ? issues.startTitle() : issues.startBody());
      const type = (text: string) =>
        field === "title" ? issues.typeTitle(text) : issues.typeBody(text);
      const draft = () => (field === "title" ? issues.titleDraft() : issues.bodyDraft());
      const finish = holdWrites();
      start();
      type("first");
      const saved = field === "title" ? issues.saveTitle() : issues.saveBody();
      await issues.openDetail("o/n", 2);
      start();
      type("second");

      finish({ status: "saved" });
      await saved;

      expect(draft()).toBe("second");
      await issues.openDetail("o/n", 1);
      expect(draft()).toBeNull();
    },
  );

  it("keeps what is typed during a save and checks it against the saved text", async () => {
    const finish = holdWrites();
    issues.startBody();
    issues.typeBody("sent");
    const saved = issues.saveBody();
    issues.typeBody("sent and more");

    finish({ status: "saved" });
    await saved;

    expect(issues.bodyDraft()).toBe("sent and more");
    tauri.answer("github_issue_edit", () => ({ status: "saved" }));
    await issues.saveBody();
    expect(lastEdit()).toEqual({ body: "sent and more", expectedBody: "sent", overwrite: false });
  });

  it("drops an editor reopened and left unchanged during a save", async () => {
    const finish = holdWrites();
    issues.startBody();
    issues.typeBody("sent");
    const saved = issues.saveBody();
    issues.cancelBody();
    issues.startBody();

    finish({ status: "saved" });
    await saved;

    expect(issues.bodyDraft()).toBeNull();
  });

  it("puts a late conflict on the issue that was saved", async () => {
    const finish = holdWrites();
    issues.startBody();
    issues.typeBody("mine");
    const saved = issues.saveBody();
    await issues.openDetail("o/n", 2);

    finish({ status: "conflict", current: "theirs" });
    await saved;

    expect(issues.conflict()).toBeNull();
    await issues.openDetail("o/n", 1);
    expect([issues.conflict(), issues.bodyDraft()]).toEqual(["theirs", "mine"]);
  });
});
