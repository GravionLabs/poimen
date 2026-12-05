// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { Component, Input, signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { HxButton } from "@gravionlabs/helix-ui";
import { beforeAll, describe, expect, it, vi } from "vitest";
import type { SpaceNode } from "../core/snapshot";
import type { SpaceRepo } from "../core/space-repos";
import { SpacesStore } from "../core/spaces-store";
import { ChangesRepos } from "./changes-repos";
import { CreatePullRequests } from "./pull-requests";

@Component({ selector: "app-changes-view", template: "" })
class ViewStub {
  @Input() dir = "";
  @Input() refreshToken = 0;
}

const REPOS: SpaceRepo[] = ["helix", "app"].map((name) => ({
  owner: "o",
  repo: name,
  path: `/t/task/${name}`,
  branch: "feat/x",
}));

const node = (repos?: SpaceRepo[]): SpaceNode => ({
  workspace: {
    space_id: "m",
    label: "Task",
    number: 1,
    agent_status: "idle",
    cwd: "/t/task",
    ...(repos ? { repos } : {}),
  },
  rows: [],
});

function setup(space: SpaceNode) {
  TestBed.resetTestingModule();
  const open = vi.fn(async () => undefined);
  TestBed.configureTestingModule({
    providers: [{ provide: SpacesStore, useValue: { spaces: signal([space]) } }],
  });
  TestBed.overrideComponent(ChangesRepos, {
    set: {
      imports: [ViewStub, HxButton],
      providers: [{ provide: CreatePullRequests, useValue: fakePrs(open) }],
      templateUrl: undefined,
      template: readFileSync("src/app/changes/changes-repos.html", "utf8").replace(
        "<app-pull-requests-dialog />",
        "",
      ),
    },
  });
  const fixture = TestBed.createComponent(ChangesRepos);
  fixture.componentRef.setInput("dir", "/t/task");
  fixture.detectChanges();
  const el = fixture.nativeElement as HTMLElement;
  return { fixture, el, open };
}

function fakePrs(open: () => Promise<void>) {
  return {
    dir: signal(""),
    reading: signal(false),
    dialog: signal(null),
    open,
  };
}

const views = (el: HTMLElement) => [...el.querySelectorAll("app-changes-view")];

describe("ChangesRepos (#1439)", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  it("shows one section with a header per repository of a multi-repo space", () => {
    const { el } = setup(node(REPOS));
    const heads = [...el.querySelectorAll(".repo-head")].map((h) => [
      h.querySelector(".name")?.textContent,
      h.querySelector(".branch")?.textContent,
    ]);
    expect(heads).toEqual([
      ["helix", "feat/x"],
      ["app", "feat/x"],
    ]);
    expect(views(el)).toHaveLength(2);
  });

  it("collapses a section and refreshes all with one button", () => {
    const { fixture, el } = setup(node(REPOS));
    (el.querySelector(".toggle") as HTMLButtonElement).click();
    fixture.detectChanges();
    expect(views(el)).toHaveLength(1);
    (el.querySelector(".refresh-all") as HTMLButtonElement).click();
    fixture.detectChanges();
    const debug = fixture.debugElement.queryAll((d) => d.name === "app-changes-view");
    expect(debug.map((d) => d.componentInstance.refreshToken)).toEqual([1]);
  });

  it("asks for the pull requests of all repositories", () => {
    const { el, open } = setup(node(REPOS));
    (el.querySelector(".create-prs") as HTMLButtonElement).click();
    expect(open).toHaveBeenCalledOnce();
  });

  it("shows the one view of a single-repo space without sections", () => {
    const { el } = setup(node());
    expect(el.querySelector(".repo-head")).toBeNull();
    expect(el.querySelector(".task")).toBeNull();
    expect(views(el)).toHaveLength(1);
  });
});
