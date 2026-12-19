// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { Type } from "@angular/core";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import { TauriBridge } from "../core/tauri";
import { tauri } from "../core/tauri.mock";
import { Deliver } from "../deliver/deliver";
import { SANDBOX_GUIDE, SANDBOX_WSL_GUIDE } from "../deliver/sandbox-guide";
import { eventRows } from "../deliver/run-wire";
import { choose, shown } from "../../testing/select";
import { SandboxHostsPage } from "./sandbox-hosts-page";
import { SandboxProfilesPage } from "./sandbox-profiles-page";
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
beforeEach(() => {
  tauri.reset();
  vi.spyOn(console, "error").mockImplementation(() => undefined);
});
afterEach(() => TestBed.resetTestingModule());

function render<T>(page: Type<T>, hosts: string[] = []) {
  TestBed.overrideComponent(page, {
    set: { styleUrl: undefined, styleUrls: undefined },
  });
  const store = TestBed.inject(SettingsStore);
  store["_settings"].set({
    ...DEFAULT_SETTINGS,
    sandbox: { profile: "none", hosts },
  });
  const fixture = TestBed.createComponent(page);
  const host = fixture.nativeElement as HTMLElement;
  const until = (expected: () => void) =>
    vi.waitFor(() => {
      fixture.detectChanges();
      expected();
    });
  fixture.detectChanges();
  return { fixture, host, store, until };
}

describe("Sandbox > Setup", () => {
  it("shows the experimental mark and the Windows note, and opens the guides", async () => {
    tauri.answer("list_machines", () => []);
    tauri.answer("sandbox_status", () => ({
      state: "unsupported",
      reason: "not here",
    }));
    tauri.answer("sandbox_checks", () => []);
    const { host, until } = render(SandboxSetupPage);
    const open = vi.spyOn(TestBed.inject(TauriBridge), "openUrl").mockResolvedValue();
    await until(() => expect(host.textContent).toContain("not available on Windows"));
    expect(host.textContent).toContain("experimental");
    host.querySelector<HTMLButtonElement>("button.wsl-guide")!.click();
    expect(open).toHaveBeenCalledWith(SANDBOX_WSL_GUIDE);
    host.querySelector<HTMLButtonElement>("button.guide")!.click();
    expect(open).toHaveBeenCalledWith(SANDBOX_GUIDE);
  });
});

const SOURCES = {
  uses: [
    {
      kind: "script",
      name: "review",
      profile: "offline",
      source: "your script /s/r.md",
    },
  ],
  workflows: [{ root: "/r", path: ".github/workflows/a.md", profile: "worktree" }],
};

describe("Sandbox > Profiles", () => {
  /** The selects of the page: the default profile, then one per workflow. */
  const selects = (host: HTMLElement) => host.querySelectorAll("hx-select");

  it("lists what sets a profile with its source and writes the default", async () => {
    tauri.answer("sandbox_sources", () => SOURCES);
    tauri.answer("set_sandbox", () => null);
    const { fixture, host, until } = render(SandboxProfilesPage, ["a.example.com"]);
    await until(() => expect(host.textContent).toContain("your script /s/r.md"));
    await choose(selects(host)[0]!, "offline: the harness API only", () => fixture.detectChanges());
    await until(() =>
      expect(tauri.calls("set_sandbox")).toEqual([
        { profile: "offline", hosts: ["a.example.com"] },
      ]),
    );
  });

  it("writes the profile of one workflow", async () => {
    tauri.answer("sandbox_sources", () => SOURCES);
    tauri.answer("set_workflow_sandbox", () => null);
    const { fixture, host, until } = render(SandboxProfilesPage);
    await until(() => expect(host.textContent).toContain(".github/workflows/a.md"));
    await choose(selects(host)[1]!, "none: as you", () => fixture.detectChanges());
    await until(() =>
      expect(tauri.calls("set_workflow_sandbox")).toEqual([
        { root: "/r", path: ".github/workflows/a.md", profile: "none" },
      ]),
    );
  });

  it("puts the default profile back and shows the error of a failed write", async () => {
    tauri.answer("sandbox_sources", () => SOURCES);
    tauri.answer("set_sandbox", () => {
      throw "config.json is read-only";
    });
    const { fixture, host, until } = render(SandboxProfilesPage);
    await until(() => expect(host.textContent).toContain("your script /s/r.md"));
    const before = shown(selects(host)[0]!);
    await choose(selects(host)[0]!, "offline: the harness API only", () => fixture.detectChanges());
    await until(() => expect(host.textContent).toContain("config.json is read-only"));
    expect(shown(selects(host)[0]!)).toBe(before);
  });

  it("puts the value back and shows the error of a failed write", async () => {
    tauri.answer("sandbox_sources", () => SOURCES);
    tauri.answer("set_workflow_sandbox", () => {
      throw "config.json is read-only";
    });
    const { fixture, host, until } = render(SandboxProfilesPage);
    await until(() => expect(host.textContent).toContain(".github/workflows/a.md"));
    const before = shown(selects(host)[1]!);
    await choose(selects(host)[1]!, "none: as you", () => fixture.detectChanges());
    await until(() => expect(host.textContent).toContain("config.json is read-only"));
    expect(shown(selects(host)[1]!)).toBe(before);
    expect(fixture.componentInstance["workflows"]()[0]!.profile).toBe("worktree");
  });
});

describe("Sandbox > Hosts", () => {
  const enter = (host: HTMLElement, value: string) => {
    const input = host.querySelector<HTMLInputElement>("input.sandbox-host")!;
    input.value = value;
    input.dispatchEvent(new Event("input"));
    host.querySelector<HTMLButtonElement>("button.add")!.click();
  };

  it("adds a host in its stored form and removes one", async () => {
    tauri.answer("set_sandbox", () => null);
    const { host, until } = render(SandboxHostsPage, ["a.example.com"]);
    enter(host, "GHES.Example.com.");
    await until(() =>
      expect(tauri.calls("set_sandbox")).toEqual([
        { profile: "none", hosts: ["a.example.com", "ghes.example.com"] },
      ]),
    );
    await until(() => expect(host.textContent).toContain("ghes.example.com"));
    host.querySelector<HTMLButtonElement>('[aria-label="Remove a.example.com"]')!.click();
    expect(tauri.calls("set_sandbox")[1]).toEqual({
      profile: "none",
      hosts: ["ghes.example.com"],
    });
  });

  it("says why an entry is refused and writes nothing", async () => {
    const { host, until } = render(SandboxHostsPage);
    enter(host, "127.0.0.1");
    await until(() => expect(host.textContent).toContain("An IP address is not taken."));
    expect(tauri.calls("set_sandbox")).toEqual([]);
  });

  it("marks a listed entry that is not a valid host with its reason", () => {
    const { host } = render(SandboxHostsPage, ["a.example.com", "nodot"]);
    const rows = host.querySelectorAll('[aria-label="Your own hosts"] li');
    expect(rows[0]!.textContent).not.toContain("needs a dot");
    expect(rows[1]!.textContent).toContain("The name needs a dot");
  });

  it("refuses an entry whose stored form is in the list already", async () => {
    const { host, until } = render(SandboxHostsPage, ["Git.Corp.example"]);
    enter(host, "git.corp.example");
    await until(() =>
      expect(host.textContent).toContain("git.corp.example is in the list already."),
    );
    expect(tauri.calls("set_sandbox")).toEqual([]);
  });

  it("puts the list back, keeps the input and shows the error of a failed write", async () => {
    tauri.answer("set_sandbox", () => {
      throw "config.json is read-only";
    });
    const { host, until } = render(SandboxHostsPage);
    enter(host, "b.example.com");
    await until(() => expect(host.textContent).toContain("config.json is read-only"));
    expect(host.textContent).toContain("No host of your own.");
    expect(host.querySelector<HTMLInputElement>("input.sandbox-host")!.value).toBe("b.example.com");
  });

  it("lists the hosts the runs refused and allows one on the machine of its run", async () => {
    tauri.answer("sandbox_allow_host", () => null);
    const denied = { host: "git.corp.example", port: 443, profile: "worktree" };
    const events = eventRows([{ type: "sandbox.denied", denied }]);
    const card = { machine: "box", state: { kind: "ok", status: { events } } };
    TestBed.overrideProvider(Deliver, { useValue: { cards: () => [card] } });
    const { host, until } = render(SandboxHostsPage);
    expect(host.textContent).toContain("On box");
    host.querySelector<HTMLButtonElement>('[data-testid="allow-host"]')!.click();
    await until(() => expect(host.textContent).toContain("Allowed"));
    expect(tauri.calls("sandbox_allow_host")).toEqual([
      { host: "git.corp.example", machine: "box" },
    ]);
  });

  it("keeps a typed host when the page is left", () => {
    const { fixture, host } = render(SandboxHostsPage);
    const input = host.querySelector<HTMLInputElement>("input.sandbox-host")!;
    input.value = "b.example.com";
    input.dispatchEvent(new Event("input"));
    fixture.destroy();
    const back = TestBed.createComponent(SandboxHostsPage);
    back.detectChanges();
    expect(back.nativeElement.querySelector("input.sandbox-host").value).toBe("b.example.com");
  });
});
