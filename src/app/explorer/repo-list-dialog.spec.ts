// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { SpaceActions } from "../core/space-actions";
import type { SourceRoot } from "../core/source-roots-model";
import { TauriBridge } from "../core/tauri";
import {
  dialogOf,
  expectFocusInside,
  focusOpener,
  press,
} from "../ui/dialog-shell/dialog-contract";
import type { RepoListResult } from "./repo-list-model";
import { RepoListDialog } from "./repo-list-dialog";

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

const ROOT: SourceRoot = {
  path: "~/src/acme",
  provider: "github",
  url: "https://github.com/acme",
};

function listing(cloned: boolean): RepoListResult {
  return {
    path: ROOT.path,
    provider: "github",
    url: ROOT.url,
    dir: "/home/me/src/acme",
    truncated: false,
    repos: [
      {
        name: "app",
        folder: "app",
        cloned: true,
        cloned_path: "/home/me/src/acme/app",
        archived: false,
      },
      { name: "My App!", folder: "My-App", cloned, archived: false },
      { name: "old", folder: "old", cloned: false, archived: true },
    ],
  };
}

function setup(clone: () => Promise<unknown>, attach = false) {
  const create = vi.fn(async () => undefined);
  let cloned = false;
  const invoke = vi.fn(async (command: string) => {
    if (command === "repo_list") return listing(cloned);
    cloned = true;
    return clone();
  });
  const closed = vi.fn();
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: TauriBridge, useValue: { invoke } },
      { provide: SpaceActions, useValue: { create } },
    ],
  });
  TestBed.overrideComponent(RepoListDialog, {
    set: {
      templateUrl: undefined,
      template: readFileSync("src/app/explorer/repo-list-dialog.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(RepoListDialog);
  fixture.componentRef.setInput("root", ROOT);
  fixture.componentInstance.closed.subscribe(closed);
  if (attach) document.body.append(fixture.nativeElement);
  fixture.detectChanges();
  const host = fixture.nativeElement as HTMLElement;
  const button = (label: string) =>
    [...host.querySelectorAll<HTMLButtonElement>("button")].find(
      (b) => b.textContent?.trim() === label,
    );
  return { fixture, host, button, invoke, create, closed };
}

describe("RepoListDialog", () => {
  it("keeps the keyboard contract: focus inside, Escape closes, focus returns", async () => {
    document.body.replaceChildren();
    const opener = focusOpener();
    const { fixture, host, closed } = setup(async () => ({}), true);
    await fixture.whenStable();
    fixture.detectChanges();
    expect(dialogOf(host)).toBeTruthy();
    expectFocusInside(host);
    press("Escape");
    expect(closed).toHaveBeenCalled();
    fixture.destroy();
    expect(document.activeElement).toBe(opener);
  });

  it("lists cloned, missing and archived repositories with a Clone action per missing one", async () => {
    const { fixture, host, invoke } = setup(async () => ({}));
    await fixture.whenStable();
    fixture.detectChanges();
    expect(invoke).toHaveBeenCalledWith("repo_list", { path: ROOT.path });
    const rows = [...host.querySelectorAll("li")].map((li) =>
      li.textContent!.replace(/\s+/g, " ").trim(),
    );
    expect(rows[0]).toContain("app");
    expect(rows[0]).toContain("Cloned");
    expect(rows[1]).toContain("My App!");
    expect(rows[1]).toContain("clones to My-App");
    expect(rows[2]).toContain("Archived");
    const clones = [...host.querySelectorAll("button")].filter(
      (b) => b.textContent?.trim() === "Clone",
    );
    expect(clones).toHaveLength(1);
  });

  it("filters by name", async () => {
    const { fixture, host } = setup(async () => ({}));
    await fixture.whenStable();
    fixture.detectChanges();
    const input = host.querySelector<HTMLInputElement>('[name="repo-filter"]')!;
    input.value = "old";
    input.dispatchEvent(new Event("input"));
    fixture.detectChanges();
    expect([...host.querySelectorAll("li")]).toHaveLength(1);
    input.value = "zzz";
    input.dispatchEvent(new Event("input"));
    fixture.detectChanges();
    expect(host.textContent).toContain("No matching repositories");
  });

  it("clones a missing repository, reloads the list and opens the directory as a space", async () => {
    const { fixture, host, button, invoke, create } = setup(async () => ({
      path: "/home/me/src/acme/My-App",
      cloned: true,
    }));
    await fixture.whenStable();
    fixture.detectChanges();
    button("Clone")!.click();
    await fixture.whenStable();
    fixture.detectChanges();
    expect(invoke).toHaveBeenCalledWith("repo_clone", {
      path: ROOT.path,
      name: "My App!",
    });
    expect(create).toHaveBeenCalledWith("/home/me/src/acme/My-App", "");
    expect(button("Clone")).toBeUndefined();
    expect(host.textContent).toContain("Cloned");
  });

  it("shows why a clone failed and keeps the action", async () => {
    const { fixture, host, button, create } = setup(async () => {
      throw "/home/me/src/acme/My-App exists and is not a git clone";
    });
    await fixture.whenStable();
    fixture.detectChanges();
    button("Clone")!.click();
    await fixture.whenStable();
    fixture.detectChanges();
    expect(host.textContent).toContain("/home/me/src/acme/My-App exists and is not a git clone");
    expect(create).not.toHaveBeenCalled();
  });
});
