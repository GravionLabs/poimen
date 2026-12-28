// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Attention } from "./core/attention";
import { ClaudeLimits } from "./core/claude-limits";
import { EditorTabs } from "./core/editor-tabs";
import { PaneTabs } from "./core/pane-tabs";
import { SettingsStore } from "./core/settings";
import { SpacesStore } from "./core/spaces-store";
import { UiState } from "./core/ui-state";
import { AzurePulls } from "./github/azure-pulls";
import { injectTabItems } from "./tab-items";

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized
  }
});

afterEach(() => vi.useRealTimers());

describe("injectTabItems", () => {
  it("marks the tabs that call for the user, and its clock ends with it", () => {
    vi.useFakeTimers();
    const ringing = signal<ReadonlySet<string>>(new Set());
    TestBed.resetTestingModule();
    TestBed.configureTestingModule({
      providers: [
        {
          provide: SpacesStore,
          useValue: {
            all: () => ({ spaces: [], tabs: [], terminals: [] }),
            panes: () => new Map(),
          },
        },
        {
          provide: EditorTabs,
          useValue: {
            groups: signal([{ id: 1, tabs: [{ paneId: "a", pinned: true }] }]),
          },
        },
        { provide: SettingsStore, useValue: { settings: () => ({ sourceRoots: [] }) } },
        { provide: Attention, useValue: { attention: ringing, unread: () => new Set() } },
        { provide: ClaudeLimits, useValue: { pausedText: () => undefined } },
        { provide: PaneTabs, useValue: { pane: () => undefined } },
        { provide: AzurePulls, useValue: {} },
        { provide: UiState, useValue: {} },
      ],
    });
    const items = TestBed.runInInjectionContext(() => injectTabItems());
    expect(items().get(1)?.[0]).toMatchObject({ id: "a", attention: false });
    ringing.set(new Set(["a"]));
    expect(items().get(1)?.[0]).toMatchObject({ id: "a", attention: true });
    expect(vi.getTimerCount()).toBe(1);
    TestBed.resetTestingModule();
    expect(vi.getTimerCount()).toBe(0);
  });
});
