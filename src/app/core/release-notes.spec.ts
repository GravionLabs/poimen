// @vitest-environment jsdom
import { Injector, runInInjectionContext } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import {
  HX_RELEASE_NOTES_BACKEND,
  HX_RELEASE_NOTES_LINK_OPENER,
  HxReleaseNotesService,
  provideHxAppInfo,
} from "@gravionlabs/helix-app";
import { HxMessageService } from "@gravionlabs/helix-ui";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import {
  announceReleaseNotes,
  POIMEN_RELEASE_NOTES_PROVIDERS,
  poimenReleaseNotesBackend,
} from "./release-notes";
import { TauriBridge } from "./tauri";

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

afterEach(() => {
  TestBed.resetTestingModule();
  localStorage.clear();
});

const KEY = "poimen.release-notes";

/** One start of the app: `version` running, `seen` stored by an earlier start. */
async function start(version: string, channel: "stable" | "rc" = "stable", seen?: string) {
  TestBed.resetTestingModule();
  if (seen) localStorage.setItem(KEY, JSON.stringify({ seenVersion: seen }));
  const bridge = { invoke: vi.fn(async () => []), openUrl: vi.fn(async () => {}) };
  TestBed.configureTestingModule({
    providers: [
      { provide: TauriBridge, useValue: bridge },
      HxMessageService,
      provideHxAppInfo({ version, channel }),
      POIMEN_RELEASE_NOTES_PROVIDERS,
    ],
  });
  const add = vi.spyOn(TestBed.inject(HxMessageService), "add");
  const announce = vi.spyOn(TestBed.inject(HxReleaseNotesService), "announce");
  runInInjectionContext(TestBed.inject(Injector), () => announceReleaseNotes());
  await announce.mock.results[0]?.value;
  return { add, announce, bridge };
}

describe("release notes", () => {
  it("asks release_notes with the version to start after", async () => {
    const invoke = vi.fn(async () => [{ version: "1.1.0", notes: "New" }]);
    const backend = poimenReleaseNotesBackend({ invoke } as unknown as TauriBridge);
    expect(await backend.list("1.0.0")).toEqual([{ version: "1.1.0", notes: "New" }]);
    expect(await backend.list(null)).toHaveLength(1);
    expect(invoke.mock.calls).toEqual([
      ["release_notes", { since: "1.0.0" }],
      ["release_notes", { since: null }],
    ]);
  });

  it("opens links in the system browser through the bridge", async () => {
    const { bridge } = await start("1.0.0");
    await TestBed.inject(HX_RELEASE_NOTES_LINK_OPENER)!("https://example.org/x");
    expect(bridge.openUrl).toHaveBeenCalledExactlyOnceWith("https://example.org/x");
    expect(TestBed.inject(HX_RELEASE_NOTES_BACKEND)).toBeDefined();
  });

  it("shows one sticky message after an update, whose action reads the notes since then", async () => {
    const { add, bridge } = await start("1.2.0", "stable", "1.0.0");
    expect(add).toHaveBeenCalledOnce();
    const message = add.mock.calls[0]![0];
    expect(message.sticky).toBe(true);
    expect(bridge.invoke).not.toHaveBeenCalled();
    message.action!.run();
    await vi.waitFor(() =>
      expect(bridge.invoke).toHaveBeenCalledWith("release_notes", { since: "1.0.0" }),
    );
  });

  it("shows none on the next start, a first start or a downgrade", async () => {
    for (const seen of [undefined, "1.2.0", "2.0.0"]) {
      localStorage.clear();
      const { add, bridge } = await start("1.2.0", "stable", seen);
      expect(add).not.toHaveBeenCalled();
      expect(bridge.invoke).not.toHaveBeenCalled();
    }
    // The first start stored the version: the start after it says nothing either.
    localStorage.clear();
    await start("1.2.0");
    expect((await start("1.2.0")).add).not.toHaveBeenCalled();
  });

  it("does not announce in an rc build", async () => {
    const { add, announce } = await start("1.2.0-rc.1", "rc", "1.0.0");
    expect(announce).not.toHaveBeenCalled();
    expect(add).not.toHaveBeenCalled();
  });
});
