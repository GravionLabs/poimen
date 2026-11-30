// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { choose, shown } from "../../testing/select";
import { SettingsStore } from "../core/settings";
import { TauriBridge } from "../core/tauri";
import { AppearanceStep } from "./appearance-step";
import { buttonNamed, useTemplate } from "./testing.mock";

async function setup(settings: object = {}) {
  const bridge = {
    invoke: vi.fn(async (command: string): Promise<unknown> =>
      command === "get_settings" ? settings : undefined,
    ),
    listen: vi.fn(async () => () => undefined),
  };
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({ providers: [{ provide: TauriBridge, useValue: bridge }] });
  useTemplate(AppearanceStep, "appearance-step");
  await TestBed.inject(SettingsStore).start();
  const fixture = TestBed.createComponent(AppearanceStep);
  fixture.detectChanges();
  const root = fixture.nativeElement as HTMLElement;
  const writes = () => bridge.invoke.mock.calls.filter(([c]) => String(c).startsWith("set_"));
  const detect = () => fixture.detectChanges();
  return { root, writes, detect };
}

describe("AppearanceStep (#1443)", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  it("writes nothing on open", async () => {
    const { writes, root } = await setup();
    expect(writes()).toEqual([]);
    expect(shown(root.querySelector("hx-select")!)).toBe("poimen colors");
    expect(root.querySelector(".fixed")).toBeNull();
  });

  it("writes the theme", async () => {
    const { root, writes } = await setup();
    buttonNamed(root, "Dark").click();
    expect(writes()).toEqual([["set_theme", { theme: "dark" }]]);
  });

  it("writes one color scheme and says that it fixes light or dark", async () => {
    const { root, writes, detect } = await setup();
    await choose(root.querySelector("hx-select")!, "Dracula (dark)", detect);
    expect(writes()).toEqual([["set_color_schema", { schema: "dracula" }]]);
    expect(root.querySelector(".fixed")!.textContent).toContain("fixes light or dark");
  });

  it("changes one side of a light/dark pair and keeps the other", async () => {
    const pair = { light: "poimen-light", dark: "poimen-dark" };
    const { root, writes, detect } = await setup({ colorSchema: pair });
    expect(root.querySelectorAll("hx-select")).toHaveLength(2);
    await choose(root.querySelector('hx-select[data-side="dark"]')!, "Dracula", detect);
    expect(writes()).toEqual([
      ["set_color_schema", { schema: { light: "poimen-light", dark: "dracula" } }],
    ]);
  });
});
