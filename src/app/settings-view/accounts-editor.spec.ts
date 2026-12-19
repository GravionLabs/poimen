// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { defaultAccountDir } from "../core/account-setup";
import type { Account } from "../core/accounts";
import { EditorTabs } from "../core/editor-tabs";
import { HooksOffer, type HookStatus } from "../core/hooks-offer";
import { PaneActions } from "../core/pane-actions";
import { DEFAULT_SETTINGS, SettingsStore, type HarnessInfo } from "../core/settings";
import { tauri } from "../core/tauri.mock";
import {
  dialogOf,
  expectFocusInside,
  focusOpener,
  press,
} from "../ui/dialog-shell/dialog-contract";
import { AccountsEditor } from "./accounts-editor";
import { overrideEditors } from "./settings-editors.mock";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

const WORK: Account = { agent: "claude", name: "work", dir: "~/.claude-work" };
const CLAUDE: HarnessInfo = {
  id: "claude",
  command: ["claude"],
  models: [],
  defaultModel: null,
  exitInput: "/exit",
  resumeArgs: [],
  printArgs: [],
  slashSkills: true,
  available: true,
  accountEnv: "CLAUDE_CONFIG_DIR",
};
const COPILOT: HarnessInfo = { ...CLAUDE, id: "copilot", accountEnv: null };

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

beforeEach(() => document.body.replaceChildren());
afterEach(() => TestBed.resetTestingModule());

async function setup(accounts: Account[] = [WORK], hookRows: HookStatus[] = []) {
  tauri.reset();
  tauri.answer("account_add", () => ({ dir: "/home/u/.claude-home" }));
  tauri.answer("account_login", () => null);
  tauri.answer("account_remove", () => null);
  const panes = {
    openTerminalIn: vi.fn(async () => ({ terminal_id: "t9" })),
    error: signal<string | null>(null),
  };
  const tabs = { open: vi.fn() };
  const hooks = { accounts: signal(hookRows), refresh: vi.fn(async () => undefined) };
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: PaneActions, useValue: panes },
      { provide: EditorTabs, useValue: tabs },
      { provide: HooksOffer, useValue: hooks },
    ],
  });
  overrideEditors();
  TestBed.inject(SettingsStore)["_settings"].set({ ...DEFAULT_SETTINGS, accounts });
  const fixture = TestBed.createComponent(AccountsEditor);
  fixture.componentRef.setInput("harnesses", [CLAUDE, COPILOT]);
  document.body.append(fixture.nativeElement);
  fixture.detectChanges();
  const host = fixture.nativeElement as HTMLElement;
  const button = (label: string) =>
    [...host.querySelectorAll<HTMLButtonElement>("button")].find(
      (b) => b.textContent?.trim() === label || b.getAttribute("aria-label") === label,
    )!;
  const field = (name: string) => host.querySelector<HTMLInputElement>(`[name="${name}"]`)!;
  const type = (name: string, value: string) => {
    const el = field(name);
    el.value = value;
    el.dispatchEvent(new Event("input"));
    fixture.detectChanges();
  };
  const settle = async () => {
    await fixture.whenStable();
    fixture.detectChanges();
  };
  return { fixture, host, button, field, type, settle, panes, tabs, hooks };
}

describe("AccountsEditor", () => {
  it("lists the accounts with the hook state of their directories", async () => {
    const { host } = await setup(
      [WORK],
      [{ agent: "claude", account: "work", state: "installed" }],
    );
    const row = host.querySelector('[data-account="work"]')!.textContent!.replace(/\s+/g, " ");
    expect(row).toContain("Claude Code · work");
    expect(row).toContain("~/.claude-work");
    expect(row).toContain("✓ hooks installed");
  });

  it("asks for a name and a directory under the home, then adds and opens the login", async () => {
    const { host, button, field, type, settle, panes, tabs } = await setup([]);
    expect(host.textContent).toContain("No accounts yet");
    button("Add account").click();
    await settle();
    expect(host.querySelector("dialog")?.textContent).toContain("Add account");
    // Only Claude Code takes an account: no agent select.
    expect(host.querySelector('[name="account-agent"]')).toBeNull();
    expect(button("Add and log in").disabled).toBe(true);
    type("account-name", "Home Box");
    expect(field("account-dir").value).toBe("~/.claude-home-box");
    type("account-dir", "~/.claude-home");
    // A typed directory stays when the name changes.
    type("account-name", "home");
    expect(field("account-dir").value).toBe("~/.claude-home");
    button("Add and log in").click();
    await settle();
    expect(tauri.calls("account_add")).toEqual([
      { agent: "claude", name: "home", dir: "~/.claude-home" },
    ]);
    expect(panes.openTerminalIn).toHaveBeenCalledWith("/home/u/.claude-home");
    expect(tauri.calls("account_login")).toEqual([
      { terminalId: "t9", agent: "claude", name: "home" },
    ]);
    expect(tabs.open).toHaveBeenCalledWith("t9", true);
    expect(host.querySelector("dialog")).toBeNull();
    expect(TestBed.inject(SettingsStore).settings().accounts).toEqual([
      { agent: "claude", name: "home", dir: "~/.claude-home" },
    ]);
  });

  it("refuses a taken name and a relative directory before anything runs", async () => {
    const { host, button, type, settle } = await setup();
    button("Add account").click();
    await settle();
    type("account-name", "work");
    expect(host.textContent).toContain("Another account has this name");
    type("account-name", "other");
    type("account-dir", "relative/dir");
    expect(host.textContent).toContain("An absolute path or one that starts with ~");
    expect(button("Add and log in").disabled).toBe(true);
    expect(tauri.calls("account_add")).toEqual([]);
  });

  it("keeps the dialog open with the error when the add fails", async () => {
    const { host, button, type, settle, panes } = await setup([]);
    tauri.answer("account_add", () => Promise.reject("cannot create /x: permission denied"));
    button("Add account").click();
    await settle();
    type("account-name", "home");
    button("Add and log in").click();
    await settle();
    expect(host.querySelector("dialog")?.textContent).toContain("permission denied");
    expect(panes.openTerminalIn).not.toHaveBeenCalled();
    expect(TestBed.inject(SettingsStore).settings().accounts).toEqual([]);
  });

  it("removes an account after a confirmation that names what stays", async () => {
    const { host, button, settle } = await setup();
    button("Remove work").click();
    await settle();
    const dialog = host.querySelector("dialog")!;
    expect(dialog.textContent).toContain("The directory and the login in it stay");
    button("Remove account").click();
    await settle();
    expect(tauri.calls("account_remove")).toEqual([{ agent: "claude", name: "work" }]);
    expect(host.querySelector("dialog")).toBeNull();
    expect(TestBed.inject(SettingsStore).settings().accounts).toEqual([]);
  });
});

describe("AccountsEditor dialogs keep the keyboard contract", () => {
  it("Add account takes the focus, closes on Escape and gives the focus back", async () => {
    const { host, button, settle } = await setup([]);
    const opener = focusOpener();
    button("Add account").click();
    await settle();
    expect(dialogOf(host).textContent).toContain("Add account");
    expectFocusInside(host);
    press("Escape");
    await settle();
    expect(host.querySelector("dialog")).toBeNull();
    expect(document.activeElement).toBe(opener);
    expect(tauri.calls("account_add")).toEqual([]);
  });

  it("Remove account starts on Cancel, closes on Escape and gives the focus back", async () => {
    const { host, button, settle } = await setup();
    const opener = focusOpener();
    button("Remove work").click();
    await settle();
    expectFocusInside(host);
    expect(document.activeElement).toBe(dialogOf(host).querySelector(".cancel"));
    press("Escape");
    await settle();
    expect(host.querySelector("dialog")).toBeNull();
    expect(document.activeElement).toBe(opener);
    expect(tauri.calls("account_remove")).toEqual([]);
  });
});

describe("defaultAccountDir", () => {
  it("is a dot directory under the home named after agent and name", () => {
    expect(defaultAccountDir("claude", " Work 2 ")).toBe("~/.claude-work-2");
    expect(defaultAccountDir("claude", "  ")).toBe("");
  });

  it("keeps an unsaved account when the page is left", async () => {
    const { button, type, fixture } = await setup();
    button("Add account").click();
    fixture.detectChanges();
    type("account-name", "home");
    fixture.destroy();
    const back = TestBed.createComponent(AccountsEditor);
    back.componentRef.setInput("harnesses", [CLAUDE]);
    back.detectChanges();
    const page = back.nativeElement as HTMLElement;
    expect(page.querySelector<HTMLInputElement>('[name="account-name"]')!.value).toBe("home");
  });
});
