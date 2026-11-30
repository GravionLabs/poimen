// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { SettingsStore } from "../core/settings";
import { TauriBridge } from "../core/tauri";
import { AgentStep } from "./agent-step";
import { buttonNamed, useTemplate } from "./testing.mock";

const layout = (first: string, second: string) => ({
  panes: [
    { name: first, command: first },
    { name: second, command: second, split: { from: first, direction: "right", ratio: 0.5 } },
  ],
});

const FOUND = {
  agents: ["claude", "copilot"],
  seeded: true,
  layouts: { claude: layout("claude", "copilot"), copilot: layout("copilot", "claude") },
};

const SETTINGS = {
  spacesLayout: layout("claude", "copilot"),
  spaceTemplates: [{ name: "default", agent: "claude", model: "opus" }],
};

async function setup(opts: { found?: unknown; settings?: object; fail?: string[] } = {}) {
  const bridge = {
    invoke: vi.fn(async (command: string): Promise<unknown> => {
      if (opts.fail?.includes(command)) throw new Error("denied");
      if (command === "setup_agents") return opts.found ?? FOUND;
      if (command === "get_settings") return opts.settings ?? SETTINGS;
      return undefined;
    }),
    listen: vi.fn(async () => () => undefined),
  };
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({ providers: [{ provide: TauriBridge, useValue: bridge }] });
  useTemplate(AgentStep, "agent-step");
  await TestBed.inject(SettingsStore).start();
  const fixture = TestBed.createComponent(AgentStep);
  // The fake answers in microtasks: stable once the detection, and any write, has ended.
  const settle = async () => {
    fixture.detectChanges();
    await vi.waitFor(() => expect(fixture.componentInstance["busy"]()).toBe(false));
    await fixture.whenStable();
    fixture.detectChanges();
  };
  await vi.waitFor(() => {
    fixture.detectChanges();
    expect(fixture.nativeElement.querySelector(".actions, .none, .error")).not.toBeNull();
  });
  const root = fixture.nativeElement as HTMLElement;
  const writes = () => bridge.invoke.mock.calls.filter(([c]) => String(c).startsWith("set_"));
  const choose = async (name: string) => {
    buttonNamed(root, name).click();
    await settle();
  };
  return { root, writes, choose, bridge };
}

describe("AgentStep (#1443)", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  it("offers the installed agents and writes nothing on open", async () => {
    const { root, writes } = await setup();
    expect(buttonNamed(root, "Claude Code")).toBeDefined();
    expect(buttonNamed(root, "GitHub Copilot CLI")).toBeDefined();
    expect(writes()).toEqual([]);
    expect(root.querySelector(".own-layout")).toBeNull();
  });

  it("writes the default template and the seeded layout with the chosen agent first", async () => {
    const { choose, writes } = await setup();
    await choose("GitHub Copilot CLI");
    expect(writes()).toEqual([
      ["set_space_templates", { templates: [{ name: "default", match: {}, agent: "copilot" }] }],
      ["set_spaces_layout", { layout: layout("copilot", "claude") }],
    ]);
  });

  it("offers opencode when it is installed and writes it as the agent (#1497)", async () => {
    const found = {
      agents: ["claude", "opencode"],
      seeded: true,
      layouts: { opencode: layout("opencode", "claude") },
    };
    const { choose, writes } = await setup({ found });
    await choose("opencode");
    expect(writes()).toEqual([
      ["set_space_templates", { templates: [{ name: "default", match: {}, agent: "opencode" }] }],
      ["set_spaces_layout", { layout: layout("opencode", "claude") }],
    ]);
  });

  it("leaves an own layout alone and says what starts there", async () => {
    const own = { ...SETTINGS, spacesLayout: { panes: [{ name: "top", command: "htop" }] } };
    const { choose, writes, root } = await setup({
      settings: own,
      found: { ...FOUND, seeded: false },
    });
    expect(root.querySelector(".own-layout")!.textContent).toContain("htop");
    await choose("GitHub Copilot CLI");
    expect(writes().map(([c]) => c)).toEqual(["set_space_templates"]);
  });

  it("does not write the layout when the template could not be written", async () => {
    const { choose, writes } = await setup({ fail: ["set_space_templates"] });
    await choose("GitHub Copilot CLI");
    expect(writes().map(([c]) => c)).toEqual(["set_space_templates"]);
  });

  it("writes nothing over templates the backend could not read", async () => {
    const settings = { ...SETTINGS, warnings: ["spaceTemplates[x].agent must be a string"] };
    const { choose, writes, root } = await setup({ settings });
    await choose("GitHub Copilot CLI");
    expect(writes()).toEqual([]);
    expect(root.querySelector(".error")!.textContent).toContain("config.json");
  });

  it("says when no agent is installed", async () => {
    const { root } = await setup({ found: { agents: [], seeded: false, layouts: {} } });
    expect(root.querySelector(".none")!.textContent).toContain("opencode");
    expect(root.querySelector("hx-select-button")).toBeNull();
  });

  it("shows a failed detection and tries again", async () => {
    const { root, bridge } = await setup({ fail: ["setup_agents"] });
    expect(root.querySelector(".error")!.textContent).toContain("denied");
    bridge.invoke.mockClear();
    buttonNamed(root, "Try again").click();
    expect(bridge.invoke).toHaveBeenCalledWith("setup_agents");
  });
});
