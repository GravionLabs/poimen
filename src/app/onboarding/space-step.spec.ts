// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it } from "vitest";
import { SpacesStore } from "../core/spaces-store";
import { UiState } from "../core/ui-state";
import { SpaceStep } from "./space-step";
import { useTemplate } from "./testing.mock";

function text(spaces: { space_id: string; label: string }[]): string {
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: SpacesStore, useValue: { all: signal({ spaces }) } },
      { provide: UiState, useValue: { recentSpaces: signal({ a: 5 }) } },
    ],
  });
  useTemplate(SpaceStep, "space-step");
  const fixture = TestBed.createComponent(SpaceStep);
  fixture.detectChanges();
  return (fixture.nativeElement as HTMLElement).querySelector(".target")!.textContent!.trim();
}

describe("SpaceStep (#1443)", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  it("names the last focused space that Finish opens", () => {
    expect(
      text([
        { space_id: "a", label: "alpha" },
        { space_id: "b", label: "beta" },
      ]),
    ).toBe('"Finish" opens the space alpha.');
  });

  it("names the start page without spaces", () => {
    expect(text([])).toContain("start page");
  });
});
