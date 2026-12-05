// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import {
  BrowserTestingModule,
  platformBrowserTesting,
} from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import type { RepoCandidate } from "../core/repo-groups-model";
import {
  dialogOf,
  expectFocusInside,
  focusOpener,
  press,
} from "../ui/dialog-shell/dialog-contract";
import { RepoGroupDialog } from "./repo-group-dialog";

beforeAll(() => {
  getTestBed().initTestEnvironment(
    BrowserTestingModule,
    platformBrowserTesting(),
  );
});

const CANDIDATES: RepoCandidate[] = [
  { name: "api", path: "/w/shop/api", repo: "acme/api" },
  { name: "local", path: "/w/shop/local", repo: null },
  { name: "web", path: "/w/shop/web", repo: "acme/web" },
];

function setup(existing: string[] = [], attach = false) {
  const setRepoGroups = vi.fn(async () => true);
  const closed = vi.fn();
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      {
        provide: SettingsStore,
        useValue: {
          settings: signal({
            ...DEFAULT_SETTINGS,
            repoGroups: existing.map((name) => ({ name, repos: [] })),
          }),
          writeError: signal(null),
          setRepoGroups,
        },
      },
    ],
  });
  TestBed.overrideComponent(RepoGroupDialog, {
    set: {
      templateUrl: undefined,
      template: readFileSync("src/app/explorer/repo-group-dialog.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(RepoGroupDialog);
  fixture.componentRef.setInput("folder", "/w/shop");
  fixture.componentRef.setInput("candidates", CANDIDATES);
  fixture.componentInstance.closed.subscribe(closed);
  if (attach) document.body.append(fixture.nativeElement);
  fixture.detectChanges();
  const host = fixture.nativeElement as HTMLElement;
  const button = (label: string) =>
    [...host.querySelectorAll<HTMLButtonElement>("button")].find(
      (b) => b.textContent?.trim() === label,
    )!;
  return { fixture, host, button, setRepoGroups, closed };
}

describe("RepoGroupDialog", () => {
  it("keeps the keyboard contract: focus inside, Escape closes, focus returns", async () => {
    document.body.replaceChildren();
    const opener = focusOpener();
    const { fixture, host, closed } = setup([], true);
    await fixture.whenStable();
    fixture.detectChanges();
    expect(dialogOf(host)).toBeTruthy();
    expectFocusInside(host);
    press("Escape");
    expect(closed).toHaveBeenCalled();
    fixture.destroy();
    expect(document.activeElement).toBe(opener);
  });

  it("preselects the repositories and names the group after the folder", () => {
    const { host } = setup();
    const boxes = [
      ...host.querySelectorAll<HTMLInputElement>('input[type="checkbox"]'),
    ];
    expect(boxes.map((b) => b.checked)).toEqual([true, true]);
    expect(
      host.querySelector<HTMLInputElement>('[name="group-name"]')!.value,
    ).toBe("shop");
    expect(host.textContent).toContain("local: no GitHub origin, not offered");
  });

  it("writes the chosen repositories and closes", async () => {
    const { fixture, host, button, setRepoGroups, closed } = setup();
    const web = host.querySelector<HTMLInputElement>('[name="repo-web"]')!;
    web.checked = false;
    web.dispatchEvent(new Event("change"));
    fixture.detectChanges();
    button("Create group").click();
    await fixture.whenStable();
    expect(setRepoGroups).toHaveBeenCalledWith([
      { name: "shop", repos: ["acme/api"] },
    ]);
    expect(closed).toHaveBeenCalled();
  });

  it("refuses a name another group has", () => {
    const { host, button, setRepoGroups } = setup(["shop"]);
    expect(host.textContent).toContain('Another group is "shop"');
    expect(button("Create group").disabled).toBe(true);
    button("Create group").click();
    expect(setRepoGroups).not.toHaveBeenCalled();
  });
});
