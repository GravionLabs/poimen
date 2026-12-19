// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Machines } from "../core/machines";
import { TauriBridge } from "../core/tauri";
import { tauri } from "../core/tauri.mock";
import { SANDBOX_USERNS_GUIDE } from "../deliver/sandbox-guide";
import { expectFocusInside, press } from "../ui/dialog-shell/dialog-contract";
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

const check = (id: string, ok: boolean, detail: string, fix: string | null = null) => ({
  id: `sandbox-${id}`,
  ok,
  detail,
  fix,
});
/** The checks in the order of the doctor: `srt` first. */
const CHECKS = [
  check("srt", false, "not found", "poimen sandbox setup"),
  check("bwrap", true, "version 0.11.1"),
  check("socat", true, "found on the login-shell PATH"),
  check("rg", false, "not found on the login-shell PATH", "sudo apt install ripgrep"),
  check("userns", false, "not tested: fix the sandbox checks above first"),
];
const ALL_OK = CHECKS.map((c) => ({ ...c, ok: true, fix: null }));
let checks: unknown[] = CHECKS;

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

async function setup(here: unknown, there: unknown = ready, answers: unknown[] = CHECKS) {
  checks = answers;
  tauri.reset();
  tauri.answer("list_machines", () => [connected]);
  tauri.answer("sandbox_status", () => here);
  tauri.answer("sandbox_setup", () => ready);
  tauri.answer("machine_sandbox_status", () => there);
  tauri.answer("machine_sandbox_plan", () => PLAN);
  tauri.answer("machine_sandbox_run", () => undefined);
  tauri.answer("machine_sandbox_cancel", () => undefined);
  tauri.answer("sandbox_checks", () => checks);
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
  const steps = () => Array.from(el.querySelectorAll<HTMLElement>('[aria-label^="Steps"] > li'));
  const here_ = () => steps().find((li) => li.textContent!.includes("sandbox-srt"))!;
  const row = () => el.querySelector<HTMLElement>('[aria-label="srt on remote machines"] > li')!;
  const click = async (parent: HTMLElement, name: string) => {
    button(parent, name)!.click();
    await settle();
  };
  return { el, steps, here: here_, row, click, settle };
}

describe("sandbox of this computer", () => {
  it("shows the version that is set up and offers nothing", async () => {
    const { here } = await setup(ready, ready, ALL_OK);
    expect(here().textContent).toContain("srt 0.0.83");
    expect(button(here(), "Set up sandbox on this computer")).toBeUndefined();
  });

  it.each([
    ["Set up", "missing", missing, "not found"],
    ["Update", "of another version", wrong, "is version 0.0.1"],
  ])("offers %s when srt is %s and runs it at once", async (verb, _, status, reason) => {
    const answers = CHECKS.map((c) => (c.id === "sandbox-srt" ? { ...c, detail: reason } : c));
    const { here, click } = await setup(status, ready, answers);
    expect(here().textContent).toContain(reason);
    checks = ALL_OK;
    await click(here(), `${verb} sandbox on this computer`);
    expect(tauri.calls("sandbox_setup")).toHaveLength(1);
    expect(button(here(), `${verb} sandbox on this computer`)).toBeUndefined();
    expect(here().querySelector("hx-tag")!.textContent!.trim()).toBe("ok");
  });

  it("says that Windows has no sandbox and offers nothing", async () => {
    const { el } = await setup(windows, ready, []);
    expect(el.textContent).toContain("not available on Windows");
    expect(el.textContent).not.toContain("Steps on this computer");
    expect(button(el, "Set up sandbox on this computer")).toBeUndefined();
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

describe("steps of this computer", () => {
  const read = (li: HTMLElement) => ({
    name: li.querySelector("strong")!.textContent!.trim(),
    id: li.querySelector("small")!.textContent!.trim(),
    status: li.querySelector("hx-tag")!.textContent!.trim(),
    fix: li.querySelector("pre")?.textContent ?? null,
  });

  it("lists packages, srt and the test run in order with status and fix", async () => {
    const { el, steps } = await setup(missing);
    expect(el.textContent).toContain("Steps on this computer");
    expect(steps().map(read)).toEqual([
      { name: "bubblewrap", id: "sandbox-bwrap", status: "ok", fix: null },
      { name: "socat", id: "sandbox-socat", status: "ok", fix: null },
      { name: "ripgrep", id: "sandbox-rg", status: "missing", fix: "sudo apt install ripgrep" },
      // The button of the step replaces its command.
      { name: "srt 0.0.83", id: "sandbox-srt", status: "missing", fix: null },
      { name: "User namespaces", id: "sandbox-userns", status: "waiting", fix: null },
    ]);
    expect(steps()[4]!.textContent).toContain("waits for the steps above");
    expect(button(steps()[3]!, "Set up sandbox on this computer")).toBeDefined();
    expect(el.textContent).not.toContain("This computer");
  });

  it("copies exactly the fix and says so", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    const { steps, click } = await setup(missing);
    await click(steps()[2]!, "Copy the command for ripgrep");
    expect(writeText.mock.calls).toEqual([["sudo apt install ripgrep"]]);
    expect(button(steps()[2]!, "Copy the command for ripgrep")!.textContent!.trim()).toBe("Copied");
  });

  it("counts the open steps and Check again reads the checks and srt again", async () => {
    const { el, click } = await setup(missing);
    expect(el.textContent).toContain("2 of 5 steps open");
    checks = ALL_OK;
    const srtReads = tauri.calls("sandbox_status").length;
    await click(el, "Check again");
    expect(el.textContent).toContain("The sandbox is ready on this computer");
    expect(tauri.calls("sandbox_status")).toHaveLength(srtReads + 1);
  });

  it("marks a failed test run and links to the guide instead of a command", async () => {
    const failed = ALL_OK.map((c) =>
      c.id === "sandbox-userns" ? { ...c, ok: false, detail: "the test run of srt failed" } : c,
    );
    const { el, steps, click } = await setup(ready, ready, failed);
    const open = vi.spyOn(TestBed.inject(TauriBridge), "openUrl").mockResolvedValue();
    const last = steps()[4]!;
    expect(last.querySelector("hx-tag")!.textContent!.trim()).toBe("failed");
    expect(last.querySelector("pre")).toBeNull();
    expect(el.textContent).toContain("1 of 5 steps open");
    await click(last, "Why user namespaces?");
    expect(open).toHaveBeenCalledWith(SANDBOX_USERNS_GUIDE);
  });

  it("says why the checks could not be read", async () => {
    const { el, click } = await setup(ready);
    tauri.answer("sandbox_checks", () => {
      throw "cannot run bwrap";
    });
    await click(el, "Check again");
    expect(el.textContent).toContain("cannot run bwrap");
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
