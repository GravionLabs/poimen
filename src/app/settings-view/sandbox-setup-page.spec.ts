// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Machines } from "../core/machines";
import { tauri } from "../core/tauri.mock";
import { expectFocusInside, press } from "../ui/dialog-shell/dialog-contract";
import { MachinesPage } from "../machines-page/machines-page";
import { UiState } from "../core/ui-state";
import { SandboxSetupPage } from "./sandbox-setup-page";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});
afterEach(() => TestBed.resetTestingModule());

const box = { name: "box", ssh: "me@box", reposDir: "~/Source/{owner}/{repo}" };
const connected = { ...box, state: "connected", serverVersion: "1" };

const ready = { state: "ready", version: "0.0.83", path: "/d/srt", reason: null };
const missing = { state: "missing", version: "0.0.83", path: null, reason: "not found" };
const wrong = {
  ...missing,
  reason: "srt /usr/bin/srt is version 0.0.1, not 0.0.83",
  outdated: true,
};
const windows = {
  ...missing,
  state: "unsupported",
  reason: "The sandbox is not available on Windows.",
};

const PLAN = {
  machine: "box",
  ssh: "me@box",
  version: "0.0.83",
  archive: "srt-linux-x64.tar.gz",
  origin: "https://github.com/GravionLabs/poimen/releases/download/v1.0.0/srt-linux-x64.tar.gz",
  sha256: "ab".repeat(32),
  size: 50 * 1024 * 1024,
  dir: "/home/me/.local/share/poimen/srt",
  steps: [
    { id: "mkdir", label: "Create the staging directory", command: "mkdir -p x" },
    { id: "copy", label: "Copy the archive and unpack it", command: "tar -xzf - -C x" },
  ],
};

/** A button by its accessible name (`aria-label`, else its text). */
const button = (parent: HTMLElement, name: string) =>
  Array.from(parent.querySelectorAll<HTMLButtonElement>("button")).find(
    (b) => (b.getAttribute("aria-label") ?? b.textContent?.trim()) === name,
  );

async function setup(here: unknown, there: unknown = ready) {
  tauri.reset();
  tauri.answer("list_machines", () => [connected]);
  tauri.answer("sandbox_status", () => here);
  tauri.answer("sandbox_setup", () => ready);
  tauri.answer("machine_sandbox_status", () => there);
  tauri.answer("machine_sandbox_plan", () => PLAN);
  tauri.answer("machine_sandbox_run", () => undefined);
  tauri.answer("machine_sandbox_cancel", () => undefined);
  TestBed.resetTestingModule();
  TestBed.overrideComponent(SandboxSetupPage, {
    set: { styleUrl: undefined, styleUrls: undefined },
  });
  const fixture = TestBed.createComponent(SandboxSetupPage);
  await TestBed.inject(Machines).refresh();
  const settle = async () => {
    fixture.detectChanges();
    // The answers of the mocked commands arrive over a few microtasks.
    for (let i = 0; i < 20; i++) await Promise.resolve();
    await fixture.whenStable();
    fixture.detectChanges();
  };
  await settle();
  const el = fixture.nativeElement as HTMLElement;
  // The parts of the page, found by what the user reads.
  const here_ = () => el.querySelectorAll<HTMLElement>("li")[0]!;
  const row = () => el.querySelectorAll<HTMLElement>("li")[1]!;
  const click = async (parent: HTMLElement, name: string) => {
    button(parent, name)!.click();
    await settle();
  };
  return { el, here: here_, row, click, settle };
}

describe("sandbox of this computer", () => {
  it("shows the version that is set up and offers nothing", async () => {
    const { here } = await setup(ready);
    expect(here().textContent).toContain("srt 0.0.83 is set up");
    expect(button(here(), "Set up sandbox on this computer")).toBeUndefined();
  });

  it.each([
    ["Set up", "missing", missing, "not found"],
    ["Update", "of another version", wrong, "is version 0.0.1"],
  ])("offers %s when srt is %s and runs it at once", async (verb, _, status, reason) => {
    const { here, click } = await setup(status);
    expect(here().textContent).toContain(reason);
    await click(here(), `${verb} sandbox on this computer`);
    expect(tauri.calls("sandbox_setup")).toHaveLength(1);
    expect(here().textContent).toContain("srt 0.0.83 is set up");
  });

  it("says that Windows has no sandbox and offers nothing", async () => {
    const { here } = await setup(windows);
    expect(here().textContent).toContain("not available on Windows");
    expect(button(here(), "Set up sandbox on this computer")).toBeUndefined();
  });

  it("shows why the setup failed and keeps the offer", async () => {
    const { here, click } = await setup(missing);
    tauri.answer("sandbox_setup", () => {
      throw "download failed";
    });
    await click(here(), "Set up sandbox on this computer");
    expect(here().textContent).toContain("download failed");
    expect(button(here(), "Set up sandbox on this computer")).toBeDefined();
  });
});

describe("sandbox of a machine", () => {
  it("shows the version set up there", async () => {
    const { row } = await setup(ready);
    expect(row().textContent).toContain("srt 0.0.83 is set up");
    expect(tauri.calls("machine_sandbox_status")).toEqual([{ name: "box" }]);
  });

  it("plans first, writes only after the confirmation and reads the machine again", async () => {
    const { el, row, click } = await setup(ready, missing);
    await click(row(), "Set up sandbox on box");
    expectFocusInside(el);
    expect(el.textContent).toContain("Set up sandbox on box?");
    expect(el.textContent).toContain(PLAN.sha256);
    expect(tauri.calls("machine_sandbox_run")).toEqual([]);
    tauri.answer("machine_sandbox_status", () => ready);
    await click(el, "Set up on box");
    expect(tauri.calls("machine_sandbox_run")).toEqual([{ name: "box" }]);
    expect(el.textContent).toContain("srt is set up on box.");
    expect(row().textContent).toContain("srt 0.0.83 is set up");
  });

  it("drops the plan on Escape", async () => {
    const { el, row, click, settle } = await setup(ready, missing);
    await click(row(), "Set up sandbox on box");
    press("Escape");
    await settle();
    expect(el.querySelector("dialog")).toBeNull();
    expect(tauri.calls("machine_sandbox_cancel")).toEqual([{ name: "box" }]);
    expect(tauri.calls("machine_sandbox_run")).toEqual([]);
  });

  it("shows why a machine gets no srt", async () => {
    const { el, row, click } = await setup(ready, missing);
    tauri.answer("machine_sandbox_plan", () => {
      throw "there is no srt for this machine; nothing was sent";
    });
    await click(row(), "Set up sandbox on box");
    expect(el.querySelector("dialog")!.textContent).toContain("nothing was sent");
    expect(button(el, "Set up on box")).toBeUndefined();
  });
});

describe("sandbox status on the Machines page", () => {
  it("shows the state without a setup button and links to Sandbox > Setup", async () => {
    tauri.reset();
    tauri.answer("list_machines", () => [connected]);
    tauri.answer("sandbox_status", () => missing);
    tauri.answer("machine_sandbox_status", () => wrong);
    TestBed.resetTestingModule();
    const fixture = TestBed.createComponent(MachinesPage);
    await TestBed.inject(Machines).refresh();
    const el = fixture.nativeElement as HTMLElement;
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(el.textContent).toContain("is not set up");
      expect(el.textContent).toContain("is out of date");
    });
    expect(button(el, "Set up sandbox on this computer")).toBeUndefined();
    expect(button(el, "Update sandbox on box")).toBeUndefined();
    el.querySelector<HTMLButtonElement>("button.sandbox-setup-link")!.click();
    expect(TestBed.inject(UiState).settingsPage()).toBe("sandbox-setup");
  });
});
