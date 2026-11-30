// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { EditorTabs } from "../core/editor-tabs";
import { SpaceActions } from "../core/space-actions";
import { SpacesStore } from "../core/spaces-store";
import { UI_STATE_KEY, UI_STORAGE, UiState, parseLayout } from "../core/ui-state";
import { Onboarding, lastSpace } from "./onboarding";

function setup(stored?: object, spaces: { space_id: string }[] = [], loaded = true) {
  const data = new Map<string, string>();
  if (stored) data.set(UI_STATE_KEY, JSON.stringify(stored));
  const editor = { openSpace: vi.fn(), closeAll: vi.fn() };
  const actions = { ask: vi.fn() };
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      {
        provide: UI_STORAGE,
        useValue: {
          getItem: (k: string) => data.get(k) ?? null,
          setItem: (k: string, v: string) => void data.set(k, v),
        },
      },
      { provide: SpacesStore, useValue: { loaded: signal(loaded), all: signal({ spaces }) } },
      { provide: EditorTabs, useValue: editor },
      { provide: SpaceActions, useValue: actions },
    ],
  });
  const onboarding = TestBed.inject(Onboarding);
  const saved = () => parseLayout(data.get(UI_STATE_KEY) ?? null).onboarding;
  return { onboarding, editor, actions, saved, ui: TestBed.inject(UiState) };
}

describe("Onboarding (#1443)", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  it("opens by itself on a first start, records each step and hides the hooks offer", () => {
    const { onboarding, saved } = setup();
    onboarding.startIfDue();
    expect(onboarding.step()).toBe("tools");
    expect(saved()).toEqual({ lastStep: "tools" });
    onboarding.move(1);
    expect(saved()).toEqual({ lastStep: "agent" });
    onboarding.dismiss();
    expect(onboarding.step()).toBeNull();
    expect(saved()).toMatchObject({ lastStep: "agent", outcome: "dismissed" });
    expect(saved()!.closedAt).toBeDefined();
    // Still hidden in this run: the dialog offers again from the next start.
    expect(onboarding.hidesHooksOffer()).toBe(true);
  });

  it("is still due after the defaults were seeded in the same start", () => {
    const { onboarding, ui } = setup();
    ui.markDefaultsSeeded();
    onboarding.startIfDue();
    expect(onboarding.step()).toBe("tools");
  });

  it("resumes at the last step while it was never closed", () => {
    const { onboarding } = setup({ defaultsSeeded: true, onboarding: { lastStep: "appearance" } });
    onboarding.startIfDue();
    expect(onboarding.step()).toBe("appearance");
  });

  it("resumes at the first step for an unknown one", () => {
    const { onboarding } = setup({ onboarding: { lastStep: "nope" } });
    onboarding.startIfDue();
    expect(onboarding.step()).toBe("tools");
  });

  it.each([
    ["an existing installation", { defaultsSeeded: true }],
    ["a closed setup", { onboarding: { lastStep: "space", closedAt: "2026-11-30T10:00:00Z" } }],
  ])("stays closed for %s and writes nothing", (_, stored) => {
    const { onboarding, saved } = setup(stored);
    const before = saved();
    onboarding.startIfDue();
    expect(onboarding.step()).toBeNull();
    expect(onboarding.hidesHooksOffer()).toBe(false);
    expect(saved()).toEqual(before);
  });

  it("opened by hand starts at the first step and writes only when it closes", () => {
    const { onboarding, saved } = setup({ defaultsSeeded: true });
    onboarding.open();
    onboarding.go("integrations");
    expect(saved()).toBeUndefined();
    expect(onboarding.hidesHooksOffer()).toBe(true);
    onboarding.dismiss();
    expect(saved()).toMatchObject({ lastStep: "integrations", outcome: "dismissed" });
    expect(onboarding.hidesHooksOffer()).toBe(false);
  });

  it("does not move past the first and the last step", () => {
    const { onboarding } = setup();
    onboarding.open();
    onboarding.move(-1);
    expect(onboarding.step()).toBe("tools");
    onboarding.go("space");
    onboarding.move(1);
    expect(onboarding.step()).toBe("space");
  });

  it("finishes into the last focused space", () => {
    const spaces = [{ space_id: "a" }, { space_id: "b" }];
    const { onboarding, editor, saved } = setup(
      { recentSpaces: { a: 20, b: 10 }, defaultsSeeded: true },
      spaces,
    );
    onboarding.open();
    onboarding.finish();
    expect(editor.openSpace).toHaveBeenCalledWith("a");
    expect(editor.closeAll).not.toHaveBeenCalled();
    expect(saved()).toMatchObject({ outcome: "completed" });
  });

  it("finishes onto the start page without spaces", () => {
    const { onboarding, editor } = setup();
    onboarding.open();
    onboarding.finish();
    expect(editor.closeAll).toHaveBeenCalledOnce();
    expect(editor.openSpace).not.toHaveBeenCalled();
  });

  it("opens nothing before the spaces are known", () => {
    const { onboarding, editor } = setup(undefined, [], false);
    onboarding.open();
    onboarding.finish();
    expect(editor.closeAll).not.toHaveBeenCalled();
  });

  it('finishes into "New space" instead, after closing', () => {
    const { onboarding, actions, editor, saved } = setup(undefined, [{ space_id: "a" }]);
    actions.ask.mockImplementation(() => expect(onboarding.step()).toBeNull());
    onboarding.open();
    onboarding.finish(true);
    expect(actions.ask).toHaveBeenCalledOnce();
    expect(editor.openSpace).not.toHaveBeenCalled();
    expect(saved()).toMatchObject({ outcome: "completed" });
  });

  it("does nothing when finished while closed", () => {
    const { onboarding, actions, saved } = setup({ defaultsSeeded: true });
    onboarding.finish(true);
    expect(actions.ask).not.toHaveBeenCalled();
    expect(saved()).toBeUndefined();
  });
});

describe("lastSpace", () => {
  const spaces = [{ space_id: "a" }, { space_id: "b" }];

  it("takes the newest focus, else the last of the list, else nothing", () => {
    expect(lastSpace(spaces, { b: 1, a: 2, gone: 9 })).toBe("a");
    expect(lastSpace(spaces, {})).toBe("b");
    expect(lastSpace([], { a: 1 })).toBeNull();
  });
});
