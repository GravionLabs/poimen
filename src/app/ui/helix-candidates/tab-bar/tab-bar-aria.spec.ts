// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { Component } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it } from "vitest";
import { TabBar } from "./tab-bar";

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

const tabs = [
  { id: "a", label: "terminal", group: "alpha" },
  { id: "b", label: "terminal", group: "beta" },
  { id: "c", label: "solo" },
];

describe("TabBar roles", () => {
  it("keeps a tab the only control: the close mark is hidden and Delete is announced", () => {
    @Component({
      selector: "app-host",
      imports: [TabBar],
      template: `<app-tab-bar [tabs]="tabs" activeId="a" />`,
    })
    class Host {
      tabs = tabs;
    }
    TestBed.resetTestingModule();
    TestBed.overrideComponent(TabBar, {
      set: {
        templateUrl: undefined,
        styleUrl: undefined,
        template: readFileSync("src/app/ui/helix-candidates/tab-bar/tab-bar.html", "utf8"),
      },
    });
    const fixture = TestBed.createComponent(Host);
    fixture.detectChanges();
    const found = [...(fixture.nativeElement as HTMLElement).querySelectorAll('[role="tab"]')].map(
      (tab) => ({
        controls: tab.querySelectorAll("button, a, input, [tabindex], [role=button]").length,
        closeHidden: tab.querySelector(".close")!.getAttribute("aria-hidden"),
        keys: tab.getAttribute("aria-keyshortcuts"),
      }),
    );
    const only = { controls: 0, closeHidden: "true", keys: "Delete" };
    expect(found).toEqual([only, only, only]);
  });
});
