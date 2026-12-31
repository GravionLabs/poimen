// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import type { Terminal as XTerm } from "@xterm/xterm";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { Mode, StreamRecord } from "../core/backend";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import type { Terminal } from "../core/snapshot";
import { SpaceActions } from "../core/space-actions";
import { TauriBridge } from "../core/tauri";
import { TerminalStreamService } from "../core/terminal-stream";
import { FakeTauriBridge } from "../../testing/fake-tauri-bridge";

const opened = vi.hoisted(() => ({ terms: [] as unknown[] }));

// The real parser, without a screen: jsdom cannot measure or draw one.
vi.mock("@xterm/xterm", async (original) => {
  const { Terminal } = await original<typeof import("@xterm/xterm")>();
  return {
    Terminal: class extends Terminal {
      override open() {
        opened.terms.push(this);
      }
    },
  };
});
vi.mock("@xterm/addon-webgl", () => ({
  WebglAddon: class {
    activate() {}
    dispose() {}
    onContextLoss() {}
  },
}));
vi.mock("@xterm/addon-image", () => ({
  ImageAddon: class {
    activate() {}
    dispose() {}
  },
}));

import { TerminalView } from "./terminal-view";

const pane: Terminal = {
  terminal_id: "w1:p1",
  tab_id: "w1:t1",
  space_id: "w1",
  agent_status: "idle",
};
const bytes = (text: string): StreamRecord => ({
  type: "bytes",
  data: new TextEncoder().encode(text),
});
const copy = (base64: string) => bytes(`\x1b]52;c;${base64}\x07`);
const reset: StreamRecord = { type: "reset", cols: 80, rows: 24 };
const attached: StreamRecord = { type: "controller", attached: true };

const tauri = new FakeTauriBridge();
beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
    errorOnUnknownElements: false,
  });
  globalThis.ResizeObserver = class {
    observe() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
});
beforeEach(() => {
  tauri.reset();
  opened.terms = [];
});
afterEach(() => TestBed.resetTestingModule());

async function setup(wanted: Mode = "control") {
  const streams: ((record: StreamRecord) => void)[] = [];
  const input = vi.fn();
  const notify = vi.fn();
  const open = async (_: unknown, onRecord: (record: StreamRecord) => void) => {
    streams.push(onRecord);
    return { open: true, resize: async () => undefined, close: vi.fn(), input };
  };
  TestBed.configureTestingModule({
    providers: [
      { provide: SettingsStore, useValue: { settings: signal(DEFAULT_SETTINGS) } },
      { provide: TerminalStreamService, useValue: { open } },
      { provide: TauriBridge, useValue: tauri },
      { provide: SpaceActions, useValue: { notify } },
    ],
  });
  TestBed.overrideComponent(TerminalView, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      imports: [],
      template: readFileSync("src/app/terminal-view/terminal-view.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(TerminalView);
  const body = document.createElement("div");
  const shown = { value: true };
  Object.defineProperty(body, "offsetParent", {
    get: () => (shown.value ? document.body : null),
  });
  Object.assign(fixture.componentInstance, {
    body: () => ({ nativeElement: body }),
    pane: signal(pane),
    wanted: signal(wanted),
  });
  fixture.detectChanges();
  await fixture.whenStable();
  await vi.waitFor(() => expect(streams).toHaveLength(1));
  const term = opened.terms[0] as XTerm;
  /** Delivers the records to the newest stream and waits until xterm has parsed them. */
  const send = async (...records: StreamRecord[]) => {
    for (const record of records) streams.at(-1)!(record);
    await new Promise<void>((done) => term.write("", done));
    await fixture.whenStable();
  };
  await send();
  const copied = () => tauri.calls("clipboard_write_text").map((args) => args?.["text"]);
  return { fixture, streams, send, copied, input, notify, shown };
}

describe("TerminalView: a program copies with OSC 52 (#2798)", () => {
  it("writes the text of live output to the clipboard, also when a record splits it", async () => {
    const { send, copied } = await setup();
    await send(reset, bytes("\x1bc$ "), attached, bytes("\x1b]52;c;aGVsbG8"), bytes("gw7w=\x07"));
    expect(copied()).toEqual(["hello ü"]);
  });

  it("copies what a program wrote right before it ended", async () => {
    const { send, copied } = await setup();
    await send(reset, bytes("\x1bc"), attached, copy("Ynll"), {
      type: "closed",
      reason: "the process exited with code 0",
      code: "exited",
    });
    expect(copied()).toEqual(["bye"]);
  });

  it("never answers a query", async () => {
    const { send, copied, input } = await setup();
    await send(reset, bytes("\x1bc"), attached, bytes("\x1b]52;c;?\x07"));
    expect(copied()).toEqual([]);
    expect(input).not.toHaveBeenCalled();
    // The same way back is open: another query is answered.
    await send(bytes("\x1b[6n"));
    expect(input).toHaveBeenCalledWith("\x1b[1;1R");
  });

  it("copies nothing in a read-only view", async () => {
    const { send, copied } = await setup("observe");
    await send(reset, bytes("\x1bc"), copy("aGVsbG8="));
    expect(copied()).toEqual([]);
  });

  it("copies nothing while hidden and again once shown", async () => {
    const { send, copied, shown } = await setup();
    await send(reset, bytes("\x1bc"), attached);
    shown.value = false;
    await send(copy("aGlkZGVu"));
    shown.value = true;
    await send(copy("c2hvd24="));
    expect(copied()).toEqual(["shown"]);
  });

  it("copies nothing from a snapshot, on attach and after a reconnect", async () => {
    const { fixture, streams, send, copied } = await setup();
    await send(reset, copy("b2xk"), attached, copy("bmV3"));
    expect(copied()).toEqual(["new"]);
    fixture.componentInstance.reconnect(false);
    await vi.waitFor(() => expect(streams).toHaveLength(2));
    await fixture.whenStable();
    await send(reset, copy("bmV3"), attached);
    expect(copied()).toEqual(["new"]);
    await send(copy("bmV3ZXI="));
    expect(copied()).toEqual(["new", "newer"]);
  });

  it("says so when the clipboard cannot be written", async () => {
    tauri.answer("clipboard_write_text", () => {
      throw new Error("no display");
    });
    const { send, notify } = await setup();
    await send(reset, bytes("\x1bc"), attached, copy("aGVsbG8="));
    await vi.waitFor(() =>
      expect(notify).toHaveBeenCalledWith(
        "The text the program copied is not on the clipboard: Error: no display",
        "error",
      ),
    );
  });
});
