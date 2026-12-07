// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { ScriptRuns } from "../core/script-runs";
import { SpaceActions } from "../core/space-actions";
import { TauriBridge } from "../core/tauri";
import { expectFocusInside, focusOpener, press } from "../ui/dialog-shell/dialog-contract";
import { BotDialog } from "./bot-dialog";
import { BotDialogState } from "./bot-dialog-state";
import { joinPath } from "./bot-path";

const bridge = { invoke: vi.fn() };
const spaces = {
  create: vi.fn(),
  trust: vi.fn(),
  error: vi.fn(() => "no server"),
  fail: vi.fn(),
  pick: vi.fn(),
};
const scripts = { askSchedule: vi.fn(async () => undefined) };
const made = { dir: "/home/ada/poimen-bots/watcher", file: "watcher.md" };

async function setup() {
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: TauriBridge, useValue: bridge },
      { provide: SpaceActions, useValue: spaces },
      { provide: ScriptRuns, useValue: scripts },
    ],
  });
  const state = TestBed.inject(BotDialogState);
  state.ask();
  const fixture = TestBed.createComponent(BotDialog);
  const root = fixture.nativeElement as HTMLElement;
  const settle = async () => {
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
  };
  const field = (name: string) =>
    root.querySelector<HTMLInputElement>(`[formcontrolname=${name}]`)!;
  const type = async (name: string, value: string) => {
    field(name).value = value;
    field(name).dispatchEvent(new Event("input"));
    await settle();
  };
  const submit = async () => {
    root.querySelector("form")!.dispatchEvent(new Event("submit", { cancelable: true }));
    await settle();
  };
  const confirm = () => root.querySelector<HTMLButtonElement>(".confirm")!;
  const target = () => root.querySelector("[data-testid=bot-target] code")?.textContent;
  await settle();
  const browse = async (dir: string) => {
    spaces.pick.mockResolvedValue(dir);
    root.querySelector<HTMLButtonElement>(".browse")!.click();
    await settle();
  };
  return {
    fixture,
    state,
    root,
    settle,
    field,
    type,
    submit,
    confirm,
    target,
    browse,
  };
}

const created = () => bridge.invoke.mock.calls.filter(([command]) => command === "bots_create");

describe("BotDialog", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  beforeEach(() => {
    vi.clearAllMocks();
    bridge.invoke.mockImplementation(async (command: string) =>
      command === "bots_home_dir" ? "/home/ada" : made,
    );
    spaces.create.mockImplementation(async (...args: unknown[]) => {
      await (args[4] as () => Promise<void>)();
      return { space_id: "w1", created: true };
    });
  });

  it("defaults to ~/poimen-bots and shows the full target before anything is written", async () => {
    const { root, field, type, target, browse } = await setup();
    expectFocusInside(root);
    expect(field("parent").value).toBe("/home/ada/poimen-bots");
    expect(target()).toBeUndefined();
    await type("name", "watcher");
    expect(target()).toBe("/home/ada/poimen-bots/watcher");
    expect(field("parent").readOnly).toBe(true);
    await browse("/srv/elsewhere/");
    expect(target()).toBe("/srv/elsewhere/watcher");
    expect(created()).toEqual([]);
  });

  it("says what is missing on a press of the enabled button", async () => {
    const { root, type, submit, confirm } = await setup();
    expect(confirm().disabled).toBe(false);
    await type("identity", "   ");
    await submit();
    expect(root.textContent).toContain("Enter a name.");
    expect(root.textContent).toContain("Describe the bot.");
    expect(created()).toEqual([]);
  });

  it.each([
    ["name", "Enter a name."],
    ["cron", "Enter a schedule."],
    ["timezone", "Enter a time zone."],
    ["identity", "Describe the bot."],
  ])("marks the %s as required and says so while it is empty or blank", async (name, message) => {
    const { field, type, submit } = await setup();
    expect(field(name).getAttribute("aria-required")).toBe("true");
    await submit();
    for (const value of ["", "   "]) {
      await type(name, value);
      expect(field(name).closest("hx-field")!.textContent).toContain(message);
    }
  });

  it("asks for a parent directory when there is no default", async () => {
    bridge.invoke.mockRejectedValue("no home directory");
    const { field, submit } = await setup();
    expect(field("parent").getAttribute("aria-required")).toBe("true");
    await submit();
    expect(field("parent").closest("hx-field")!.textContent).toContain(
      "Choose a parent directory.",
    );
  });

  it("shows the progress while the bot is created", async () => {
    const { settle, type, submit, confirm } = await setup();
    await type("name", "watcher");
    await type("identity", "I watch.");
    let finish!: (home: typeof made) => void;
    bridge.invoke.mockReturnValue(new Promise((resolve) => (finish = resolve)));
    await submit();
    expect(confirm().getAttribute("aria-busy")).toBe("true");
    await submit();
    expect(created()).toHaveLength(1);
    finish(made);
    await settle();
  });

  it("creates the home, opens it as a space and then asks for the schedule consent", async () => {
    const { state, type, submit } = await setup();
    await type("name", "watcher");
    await type("identity", "I watch.");
    await type("cron", "0 7 * * 1");
    await type("timezone", "Europe/Zurich");
    await submit();
    expect(created()).toEqual([
      [
        "bots_create",
        {
          bot: {
            parent: "/home/ada/poimen-bots",
            name: "watcher",
            identity: "I watch.",
            cron: "0 7 * * 1",
            timezone: "Europe/Zurich",
          },
        },
      ],
    ]);
    expect(state.open()).toBe(false);
    expect(spaces.create).toHaveBeenCalledWith(
      made.dir,
      "watcher",
      null,
      null,
      expect.any(Function),
    );
    expect(scripts.askSchedule).toHaveBeenCalledExactlyOnceWith(
      { name: "watcher", fileName: "watcher.md" },
      made.dir,
    );
    // Only the dialog of the user trusts: nothing here does.
    expect(bridge.invoke.mock.calls.map(([command]) => command)).toEqual([
      "bots_home_dir",
      "bots_create",
    ]);
  });

  it("keeps the dialog open with the reason of a refusal", async () => {
    const { state, root, type, submit } = await setup();
    await type("name", "watcher");
    await type("identity", "I watch.");
    bridge.invoke.mockRejectedValue({
      field: null,
      message: "git init failed: no space",
    });
    await submit();
    expect(root.querySelector("[data-testid=bot-error]")!.textContent).toContain("git init failed");
    expect(state.open()).toBe(true);
    expect(spaces.create).not.toHaveBeenCalled();
    expect(scripts.askSchedule).not.toHaveBeenCalled();
  });

  it.each([
    ["name", "/home/ada/poimen-bots/watcher exists already"],
    ["parent", "a bot cannot live in the home directory"],
    ["cron", "invalid cron expression"],
    ["timezone", "unknown time zone"],
  ])("sets a refusal about the %s on its control", async (name, message) => {
    const { root, field, type, submit } = await setup();
    await type("name", "watcher");
    await type("identity", "I watch.");
    bridge.invoke.mockRejectedValue({ field: name, message });
    await submit();
    expect(field(name).getAttribute("aria-invalid")).toBe("true");
    expect(field(name).closest("hx-field")!.textContent).toContain(message);
    expect(root.querySelector("[data-testid=bot-error]")).toBeNull();
    // Another try asks the backend again: another field may have answered the refusal.
    await submit();
    expect(created()).toHaveLength(2);
  });

  it("refuses a name against the script name rule before it asks the backend", async () => {
    const { root, type, submit } = await setup();
    await type("identity", "I watch.");
    for (const name of ["Watcher", "-a", "a b", "a".repeat(65)]) {
      await type("name", name);
      await submit();
      expect(root.textContent).toContain("Use lowercase letters, digits and -");
    }
    expect(created()).toEqual([]);
  });

  it("still asks for the consent when the space does not open, and says why", async () => {
    spaces.create.mockResolvedValue(undefined);
    const { type, submit } = await setup();
    await type("name", "watcher");
    await type("identity", "I watch.");
    await submit();
    expect(spaces.fail).toHaveBeenCalledWith(expect.stringContaining("no server"));
    expect(scripts.askSchedule).toHaveBeenCalledOnce();
  });

  it("closes on Escape without writing and gives the focus back", async () => {
    const opener = focusOpener();
    const { fixture, state, root, settle } = await setup();
    expectFocusInside(root);
    press("Escape");
    await settle();
    expect(state.open()).toBe(false);
    expect(created()).toEqual([]);
    // The host removes the dialog once the state is closed.
    fixture.destroy();
    expect(document.activeElement).toBe(opener);
    opener.remove();
  });

  it("joins paths of both separators", () => {
    expect(joinPath("C:\\Users\\ada\\", "bot")).toBe("C:\\Users\\ada\\bot");
    expect(joinPath("/home/ada/", "bot")).toBe("/home/ada/bot");
  });
});
