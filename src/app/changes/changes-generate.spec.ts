// @vitest-environment jsdom
import { Injector, runInInjectionContext, signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it } from "vitest";
import { Attention } from "../core/attention";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { UI_STORAGE, type UiStorage } from "../core/ui-state";
import { Changes } from "./changes";

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
    teardown: { destroyAfterEach: true },
  });
});

/** Two Changes tabs over one backend, which keeps the running generations of both in one map. */
function setup() {
  const running = new Map<string, (text: string) => void>();
  const bridge = {
    invoke: async (cmd: string, args: Record<string, unknown> = {}) => {
      const id = String(args["id"]);
      if (cmd === "changes_generate_message") {
        return new Promise<string>((r) => running.set(id, r));
      }
      if (cmd === "changes_generate_cancel") {
        running.get(id)?.("cancelled");
        return running.delete(id);
      }
      return undefined;
    },
  };
  const storage = { getItem: () => null, setItem: () => undefined } as unknown as UiStorage;
  TestBed.configureTestingModule({
    providers: [
      { provide: TauriBridge, useValue: bridge },
      { provide: UI_STORAGE, useValue: storage },
      { provide: SpacesStore, useValue: { panes: signal(new Map()) } },
      { provide: Attention, useValue: new Attention() },
    ],
  });
  const tab = () => {
    const changes = runInInjectionContext(TestBed.inject(Injector), () => new Changes());
    changes.messageHarness.set("claude");
    changes.list.set({
      base: "HEAD",
      scope: "uncommitted",
      from: "HEAD",
      files: [{ path: "a.ts", status: "modified", staged: true, added: 1, removed: 0 }],
      operation: null,
    } as unknown as NonNullable<ReturnType<Changes["list"]>>);
    return changes;
  };
  return { running, first: tab(), second: tab() };
}

describe("cancelling a generated commit message", () => {
  it("stops the generation of its own tab and leaves the other one cancellable", async () => {
    const { running, first, second } = setup();
    const a = first.generateMessage();
    const b = second.generateMessage();
    expect(running.size).toBe(2);

    await first.cancelGenerate();
    await a;
    expect(running.size).toBe(1);
    expect(second.generating()).toBe(true);

    await second.cancelGenerate();
    await b;
    expect(running.size).toBe(0);
  });
});
