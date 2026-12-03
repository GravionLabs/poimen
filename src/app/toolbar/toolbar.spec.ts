// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { Component, signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { HxAppToolbar } from "@gravionlabs/helix-desktop";
import { HxButton, HxTooltip } from "@gravionlabs/helix-ui";
import { beforeAll, describe, expect, it } from "vitest";
import { nextTheme, type ThemeSetting } from "../core/settings";
import type { PinnedButton } from "../core/pinned-scripts-model";
import { ContextMenu } from "../ui/context-menu/context-menu";
import {
  INLINE_SCRIPTS,
  fixedLabel,
  overflowGroups,
  scriptTip,
  splitScripts,
  themeLabel,
} from "./toolbar";

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

describe("themeLabel", () => {
  it("states the current theme and the next one", () => {
    expect(themeLabel("system")).toBe("Theme: system (click for light)");
    expect(themeLabel("light")).toBe("Theme: light (click for dark)");
    expect(themeLabel("dark")).toBe("Theme: dark (click for system)");
  });
});

interface Options {
  theme?: ThemeSetting;
  fixedBy?: string | null;
  outputOpen?: boolean;
  scripts?: PinnedButton[];
}

/** The template of the toolbar on a host that has its members (the specs run without the compiler). */
function mount(options: Options = {}) {
  const emitted = {
    theme: [] as ThemeSetting[],
    output: 0,
    scripts: [] as string[],
  };
  @Component({
    selector: "app-host",
    imports: [ContextMenu, HxAppToolbar, HxButton, HxTooltip],
    template: readFileSync("src/app/toolbar/toolbar.html", "utf8"),
  })
  class Host {
    theme = () => options.theme ?? "system";
    fixedBy = () => options.fixedBy ?? null;
    fixed = fixedLabel;
    themeChange = { emit: (t: ThemeSetting) => emitted.theme.push(t) };
    outputOpen = () => options.outputOpen ?? false;
    outputToggle = { emit: () => emitted.output++ };
    spacePanelOpen = () => false;
    spacePanelToggle = { emit: () => undefined };
    label = themeLabel;
    next = nextTheme;
    split = () => splitScripts(options.scripts ?? []);
    moreGroups = () => overflowGroups(this.split().overflow);
    moreAt = signal<{ x: number; y: number } | null>(null);
    tip = scriptTip;
    run = (n: string) => emitted.scripts.push(n);
    openMore() {
      this.moreAt.set({ x: 10, y: 10 });
    }
    pickMore(name: string) {
      this.moreAt.set(null);
      emitted.scripts.push(name);
    }
  }
  TestBed.resetTestingModule();
  const fixture = TestBed.createComponent(Host);
  fixture.detectChanges();
  return { fixture, el: fixture.nativeElement as HTMLElement, emitted };
}

describe("theme button", () => {
  const render = (theme: ThemeSetting, fixedBy: string | null = null) => {
    const { el, emitted } = mount({ theme, fixedBy });
    return {
      button: el.querySelector<HTMLButtonElement>(".theme-button")!,
      emitted: emitted.theme,
    };
  };

  it.each([
    ["system", "auto", "light"],
    ["light", "sun", "dark"],
    ["dark", "moon", "system"],
  ] as const)("%s shows the %s icon and cycles to %s", (theme, icon, next) => {
    const { button, emitted } = render(theme);
    expect(button.tagName).toBe("BUTTON");
    expect(button.querySelector(`svg.${icon}`)).not.toBeNull();
    expect(button.getAttribute("aria-label")).toBe(themeLabel(theme));
    button.click();
    expect(emitted).toEqual([next]);
  });

  it("is disabled with a tooltip naming the color schema that fixes the theme", () => {
    const { button, emitted } = render("system", "dracula");
    expect(button.disabled).toBe(true);
    expect(button.getAttribute("aria-label")).toBe("Theme fixed by color schema dracula");
    button.click();
    expect(emitted).toEqual([]);
  });

  it("is enabled without a fixing color schema", () => {
    expect(render("light").button.disabled).toBe(false);
  });
});

describe("output button", () => {
  it("shows the pressed state and emits a toggle on click", () => {
    const { el, emitted } = mount({ outputOpen: true });
    const button = [...el.querySelectorAll("button")].find(
      (b) => b.textContent?.trim() === "Output",
    )!;
    expect(button.getAttribute("aria-pressed")).toBe("true");
    button.click();
    expect(emitted.output).toBe(1);
  });
});

const pin = (name: string, more: Partial<PinnedButton> = {}): PinnedButton => ({
  name,
  description: `${name} does it`,
  reason: null,
  ...more,
});

describe("pinned scripts (#1317)", () => {
  const buttons = (el: HTMLElement) => [
    ...el.querySelectorAll<HTMLButtonElement>("[data-testid=pinned-script]"),
  ];

  it("shows one small outlined secondary button per script in the pinned order", () => {
    const { el } = mount({ scripts: [pin("review"), pin("notes")] });
    const found = buttons(el);
    expect(found.map((b) => b.textContent?.trim())).toEqual(["review", "notes"]);
    expect(found[0].getAttribute("variant")).toBe("outlined");
    expect(found[0].getAttribute("severity")).toBe("secondary");
    expect(found[0].getAttribute("size")).toBe("small");
    expect(el.querySelector("[data-testid=pinned-more]")).toBeNull();
  });

  it("shows nothing without a pinned script", () => {
    const { el } = mount();
    expect(buttons(el)).toEqual([]);
  });

  it("starts the script by name on a click", () => {
    const { el, emitted } = mount({ scripts: [pin("review"), pin("notes")] });
    buttons(el)[1].click();
    expect(emitted.scripts).toEqual(["notes"]);
  });

  it("disables a script that cannot run and gives the reason as its tooltip", () => {
    const { el, emitted } = mount({
      scripts: [pin("ok"), pin("file", { reason: "needs an open file" })],
    });
    const [ok, file] = buttons(el);
    expect(ok.disabled).toBe(false);
    expect(file.disabled).toBe(true);
    file.click();
    expect(emitted.scripts).toEqual([]);
    expect(scriptTip(pin("file", { reason: "needs an open file" }))).toBe("needs an open file");
    expect(scriptTip(pin("ok"))).toBe("ok does it");
    expect(scriptTip(pin("none", { description: null }))).toBe("");
  });

  it("collapses the scripts beyond the limit into an overflow menu", () => {
    const all = ["a", "b", "c", "d", "e", "f"].map((n) =>
      n === "f" ? pin(n, { reason: "needs an open file" }) : pin(n),
    );
    expect(INLINE_SCRIPTS).toBe(4);
    const { el, fixture, emitted } = mount({ scripts: all });
    expect(buttons(el).map((b) => b.textContent?.trim())).toEqual(["a", "b", "c", "d"]);
    const more = el.querySelector<HTMLButtonElement>("[data-testid=pinned-more]")!;
    expect(more.textContent?.trim()).toBe("+2");
    more.click();
    fixture.detectChanges();
    const items = [...document.querySelectorAll<HTMLElement>("[role=menuitem]")];
    expect(items.map((i) => i.textContent?.trim())).toEqual(["e", "f"]);
    items[0].click();
    expect(emitted.scripts).toEqual(["e"]);
  });

  it("splits at the limit and gives a disabled menu entry its reason", () => {
    const all = Array.from({ length: 5 }, (_, i) => pin(`s${i}`));
    expect(splitScripts(all).overflow.map((b) => b.name)).toEqual(["s4"]);
    expect(splitScripts(all.slice(0, 4)).overflow).toEqual([]);
    const [group] = overflowGroups([pin("x", { reason: "needs an open file" })]);
    expect(group.items).toEqual([{ id: "x", label: "x", disabled: "needs an open file" }]);
  });
});
