// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import type { SourceRoot } from "../core/source-roots-model";
import {
  dialogOf,
  expectFocusInside,
  focusOpener,
  press,
} from "../ui/dialog-shell/dialog-contract";
import { SourceRootDialog } from "./source-root-dialog";

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

const OTHER: SourceRoot = { path: "~/other", provider: "github", url: "https://github.com/o" };

function setup(existing: SourceRoot | null = null, roots: SourceRoot[] = [], attach = false) {
  const setSourceRoots = vi.fn(async () => true);
  const closed = vi.fn();
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      {
        provide: SettingsStore,
        useValue: {
          settings: signal({ ...DEFAULT_SETTINGS, home: "/home/me", sourceRoots: roots }),
          writeError: signal(null),
          setSourceRoots,
        },
      },
    ],
  });
  TestBed.overrideComponent(SourceRootDialog, {
    set: {
      templateUrl: undefined,
      template: readFileSync("src/app/explorer/source-root-dialog.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(SourceRootDialog);
  fixture.componentRef.setInput("folder", "/home/me/src/acme");
  fixture.componentRef.setInput("existing", existing);
  fixture.componentInstance.closed.subscribe(closed);
  if (attach) document.body.append(fixture.nativeElement);
  fixture.detectChanges();
  const host = fixture.nativeElement as HTMLElement;
  const button = (label: string) =>
    [...host.querySelectorAll<HTMLButtonElement>("button")].find(
      (b) => b.textContent?.trim() === label,
    )!;
  const typeUrl = (value: string) => {
    const el = host.querySelector<HTMLInputElement>('[name="root-url"]')!;
    el.value = value;
    el.dispatchEvent(new Event("input"));
    fixture.detectChanges();
  };
  return { fixture, host, button, typeUrl, setSourceRoots, closed };
}

describe("SourceRootDialog", () => {
  it("keeps the keyboard contract: focus inside, Escape closes, focus returns", async () => {
    document.body.replaceChildren();
    const opener = focusOpener();
    const { fixture, host, closed } = setup(null, [], true);
    await fixture.whenStable();
    fixture.detectChanges();
    expect(dialogOf(host)).toBeTruthy();
    expectFocusInside(host);
    press("Escape");
    expect(closed).toHaveBeenCalled();
    fixture.destroy();
    expect(document.activeElement).toBe(opener);
  });

  it("cannot save without a URL that fits the provider", () => {
    const { button, typeUrl, host, setSourceRoots } = setup();
    expect(button("Save root").disabled).toBe(true);
    typeUrl("https://dev.azure.com/acme/Shop");
    expect(button("Save root").disabled).toBe(true);
    expect(host.textContent).toContain("Use https://github.com/<owner>");
    button("Save root").click();
    expect(setSourceRoots).not.toHaveBeenCalled();
  });

  it("appends the folder as ~/… with the URL and closes", async () => {
    const { fixture, button, typeUrl, setSourceRoots, closed } = setup(null, [OTHER]);
    typeUrl(" https://github.com/acme ");
    button("Save root").click();
    await fixture.whenStable();
    expect(setSourceRoots).toHaveBeenCalledWith([
      OTHER,
      { path: "~/src/acme", provider: "github", url: "https://github.com/acme" },
    ]);
    expect(closed).toHaveBeenCalled();
  });

  it("replaces the entry of a folder that already is a root", async () => {
    const mine: SourceRoot = {
      path: "~/src/acme",
      provider: "github",
      url: "https://github.com/acme",
    };
    const { fixture, host, button, typeUrl, setSourceRoots } = setup(mine, [OTHER, mine]);
    expect(host.querySelector<HTMLInputElement>('[name="root-url"]')!.value).toBe(mine.url);
    typeUrl("https://github.com/acme2");
    button("Save root").click();
    await fixture.whenStable();
    expect(setSourceRoots).toHaveBeenCalledWith([
      OTHER,
      { path: "~/src/acme", provider: "github", url: "https://github.com/acme2" },
    ]);
  });
});
