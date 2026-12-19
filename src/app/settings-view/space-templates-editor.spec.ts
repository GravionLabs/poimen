// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import type { SpaceTemplate } from "../core/space-templates";
import { TauriBridge } from "../core/tauri";
import { tauri } from "../core/tauri.mock";
import { SpaceTemplatesEditor } from "./space-templates-editor";
import { SettingsImportPanel } from "./settings-import-panel";
import { choose as chooseOption, optionLabels, shown } from "../../testing/select";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

const DEFAULT_LAYOUT = {
  panes: [
    { name: "agent", command: "claude", split: null },
    { name: "shell", command: null, split: { from: "agent", direction: "down", ratio: 0.5 } },
  ],
};

const HARNESSES = [
  {
    id: "claude",
    command: ["claude"],
    models: ["opus", "sonnet"],
    defaultModel: null,
    available: true,
  },
  { id: "copilot", command: ["copilot"], models: ["auto"], defaultModel: null, available: false },
];

const WORK: SpaceTemplate = {
  name: "Work",
  dir: "~/src",
  remote: null,
  agent: "claude",
  model: "opus",
  layout: null,
};
const DEFAULT_TEMPLATE: SpaceTemplate = {
  name: "default",
  dir: null,
  remote: null,
  agent: "claude",
  model: null,
  layout: null,
};
const AZ: SpaceTemplate = {
  name: "Azure",
  dir: null,
  remote: { provider: "azure-devops", organization: "acme", project: "Flex" },
  agent: "copilot",
  model: null,
  layout: null,
};

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

afterEach(() => TestBed.resetTestingModule());

async function setup(
  spaceTemplates: SpaceTemplate[] = [],
  extra: Partial<typeof DEFAULT_SETTINGS> = {},
) {
  tauri.reset();
  tauri.answer("default_spaces_layout", () => DEFAULT_LAYOUT);
  tauri.answer("get_harnesses", () => HARNESSES);
  tauri.answer("project_config", () => ({
    config: {
      presets: [
        {
          name: "review",
          layout: { panes: [{ name: "diff", command: "git diff", split: null }] },
        },
      ],
    },
    warnings: [],
  }));
  TestBed.resetTestingModule();
  TestBed.overrideComponent(SettingsImportPanel, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      styleUrls: undefined,
      template: readFileSync("src/app/settings-view/settings-import-panel.html", "utf8"),
    },
  });
  TestBed.overrideComponent(SpaceTemplatesEditor, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      styleUrls: undefined,
      template: readFileSync("src/app/settings-view/space-templates-editor.html", "utf8"),
    },
  });
  const store = TestBed.inject(SettingsStore);
  store["_settings"].set({ ...DEFAULT_SETTINGS, home: "/home/jk", ...extra, spaceTemplates });
  const fixture = TestBed.createComponent(SpaceTemplatesEditor);
  fixture.detectChanges();
  await new Promise((resolve) => setTimeout(resolve));
  fixture.detectChanges();
  const host = fixture.nativeElement as HTMLElement;
  const button = (text: string) =>
    [...host.querySelectorAll<HTMLButtonElement>("button")].find(
      (b) => b.textContent?.trim() === text || b.getAttribute("aria-label") === text,
    )!;
  const press = (text: string) => {
    button(text).click();
    fixture.detectChanges();
  };
  const input = (name: string) => host.querySelector<HTMLInputElement>(`[name=${name}]`)!;
  const select = (name: string) => host.querySelector<HTMLElement>(`hx-select[name=${name}]`)!;
  const type = (el: HTMLInputElement, value: string) => {
    el.value = value;
    el.dispatchEvent(new Event("input"));
    fixture.detectChanges();
  };
  const settle = () => fixture.detectChanges();
  const choose = (el: HTMLElement, label: string) => chooseOption(el, label, settle);
  const labels = (name: string) => optionLabels(select(name), settle);
  const saved = async () => {
    press("Save");
    await fixture.whenStable();
    await new Promise((resolve) => setTimeout(resolve));
    fixture.detectChanges();
  };
  return { fixture, host, store, button, press, input, select, type, choose, labels, saved };
}

describe("SpaceTemplatesEditor", () => {
  beforeEach(() => vi.spyOn(console, "warn").mockImplementation(() => undefined));

  it("says so when there are no templates, and offers the default", async () => {
    const { host, button } = await setup();
    expect(host.textContent).toContain("No templates yet: new spaces use no template");
    expect(host.querySelector("[data-testid=default-template]")?.textContent).toContain(
      "None: new spaces use no template",
    );
    expect(button("Add default")).toBeDefined();
    expect(button("Edit default")).toBeUndefined();
  });

  it("lists the default entry first, then the templates with name, match and agent", async () => {
    const { host } = await setup([WORK, AZ]);
    const rows = [...host.querySelectorAll("li.row-item")].map((r) =>
      r.textContent?.replace(/\s+/g, " ").trim(),
    );
    expect(rows[0]).toContain("Default");
    expect(rows[0]).toContain("None");
    expect(rows[1]).toContain("Work");
    expect(rows[1]).toContain("~/src");
    expect(rows[1]).toContain("claude · opus");
    expect(rows[2]).toContain("azure acme/Flex");
    expect(rows[2]).toContain("copilot");
  });

  it("shows the default template in the Default entry, not in the list", async () => {
    const { host } = await setup([WORK, DEFAULT_TEMPLATE]);
    const rows = [...host.querySelectorAll("li.row-item")];
    expect(rows).toHaveLength(2);
    expect(rows[0].textContent).toContain("default");
    expect(rows[1].textContent).toContain("Work");
  });

  it("adds the default template from the Default entry, without directory and remote", async () => {
    const { host, press, saved, input } = await setup([WORK]);
    press("Add default");
    expect(input("name").value).toBe("default");
    expect(host.querySelector("[name=dir]")).toBeNull();
    expect(host.querySelector("hx-select[name=provider]")).toBeNull();
    await saved();
    expect(tauri.calls("set_space_templates")).toEqual([
      {
        templates: [
          { name: "Work", match: { dir: "~/src" }, agent: "claude", model: "opus" },
          { name: "default", match: {}, agent: "claude" },
        ],
      },
    ]);
  });

  it("edits the default in the form without directory and remote", async () => {
    const { host, press } = await setup([WORK, DEFAULT_TEMPLATE]);
    press("Edit default");
    expect(host.querySelector("[name=dir]")).toBeNull();
    expect(host.querySelector("hx-select[name=provider]")).toBeNull();
    expect(host.querySelector("[name=name]")).not.toBeNull();
  });

  it("refuses a second default template from the form", async () => {
    const { host, button, input, type, choose, select, press } = await setup([DEFAULT_TEMPLATE]);
    press("Add template");
    await choose(select("agent"), "claude");
    type(input("name"), "Other");
    expect(host.textContent).toContain("Another template is the default");
    expect(button("Save").disabled).toBe(true);
  });

  it("adds a template and writes only spaceTemplates", async () => {
    const { host, button, input, select, type, choose, saved, press } = await setup([WORK]);
    press("Add template");
    await choose(select("agent"), "claude");
    expect(button("Save").disabled).toBe(true);
    type(input("name"), "Flex");
    await choose(select("provider"), "GitHub");
    type(input("owner"), "GravionLabs");
    await choose(select("model"), "sonnet");
    expect(button("Save").disabled).toBe(false);
    await saved();
    expect(tauri.calls("set_space_templates")).toEqual([
      {
        templates: [
          { name: "Work", match: { dir: "~/src" }, agent: "claude", model: "opus" },
          {
            name: "Flex",
            match: { remote: { provider: "github", owner: "GravionLabs" } },
            agent: "claude",
            model: "sonnet",
          },
        ],
      },
    ]);
    expect(host.querySelector("form")).toBeNull();
    expect(host.querySelectorAll("li.row-item")).toHaveLength(3);
  });

  it("picks a named layout by name and writes it as a string", async () => {
    const layouts = [
      {
        name: "review",
        tabs: [
          {
            name: "agent",
            root: { kind: "terminal" as const, name: null, command: null, cwd: null },
            children: [],
            place: null,
          },
        ],
      },
    ];
    const { host, input, select, type, choose, labels, saved, press } = await setup([], {
      layouts,
    });
    press("Add template");
    await choose(select("agent"), "claude");
    type(input("name"), "Flex");
    expect(await labels("layout")).toContain("Layout: review");
    await choose(select("layout"), "Layout: review");
    // A named layout has no panes to edit here.
    expect(host.querySelector(".panes")).toBeNull();
    await saved();
    expect(tauri.calls("set_space_templates")).toEqual([
      { templates: [{ name: "Flex", match: {}, agent: "claude", layout: "review" }] },
    ]);
  });

  it("shows a template's missing layout name instead of dropping it", async () => {
    const { select, press } = await setup([{ ...WORK, layout: "gone" }]);
    press("Edit Work");
    expect(shown(select("layout"))).toBe("Layout: gone (missing)");
  });

  it("edits a template in place", async () => {
    const { input, type, saved, press } = await setup([WORK, AZ]);
    press("Edit Work");
    expect(input("name").value).toBe("Work");
    type(input("name"), "Home");
    type(input("dir"), "/srv/app");
    await saved();
    const [call] = tauri.calls("set_space_templates") as { templates: { name: string }[] }[];
    expect(call.templates.map((t) => t.name)).toEqual(["Home", "Azure"]);
    expect(call.templates[0]).toMatchObject({ match: { dir: "/srv/app" } });
  });

  it("removes a template", async () => {
    const { host, fixture, press } = await setup([WORK, AZ]);
    press("Remove Work");
    await fixture.whenStable();
    fixture.detectChanges();
    expect(tauri.calls("set_space_templates")).toEqual([
      {
        templates: [
          {
            name: "Azure",
            match: { remote: { provider: "azure-devops", organization: "acme", project: "Flex" } },
            agent: "copilot",
          },
        ],
      },
    ]);
    expect(host.querySelectorAll("li.row-item")).toHaveLength(2);
  });

  it("shows the write error and keeps the form when the backend refuses", async () => {
    const { host, input, type, saved, fixture, press } = await setup([WORK]);
    tauri.answer("set_space_templates", () => {
      throw "spaceTemplates: duplicate name";
    });
    press("Edit Work");
    type(input("name"), "Other");
    await saved();
    fixture.detectChanges();
    expect(host.querySelector("[role=alert]")?.textContent).toContain("duplicate name");
    expect(host.querySelector("form")).not.toBeNull();
    expect(host.querySelectorAll("li.row-item")[1]?.textContent).toContain("Work");
  });

  describe("validation", () => {
    it("requires a unique name", async () => {
      const { host, button, input, type, press } = await setup([WORK, AZ]);
      press("Edit Work");
      type(input("name"), "Azure");
      expect(host.querySelector(".hx-field-error-shown")?.textContent).toContain('"Azure"');
      expect(button("Save").disabled).toBe(true);
      type(input("name"), "  ");
      expect(host.querySelector(".hx-field-error-shown")?.textContent).toContain(
        "name is required",
      );
      type(input("name"), "Work");
      expect(button("Save").disabled).toBe(false);
    });

    it("allows no match (the default template) and requires an absolute directory", async () => {
      const { host, button, input, type, choose, select, press } = await setup([WORK]);
      press("Edit Work");
      type(input("dir"), "");
      expect(button("Save").disabled).toBe(false);
      type(input("dir"), "relative/path");
      expect(host.textContent).toContain("absolute directory");
      type(input("dir"), "C:\\src");
      expect(button("Save").disabled).toBe(false);
      await choose(select("provider"), "Azure DevOps");
      expect(host.textContent).toContain("organization and the project are required");
      expect(button("Save").disabled).toBe(true);
      type(input("organization"), "acme");
      type(input("project"), "Flex");
      expect(button("Save").disabled).toBe(false);
    });

    it("rejects an unknown harness", async () => {
      const { host, button, type, input, press } = await setup([
        { ...WORK, agent: "gone" } as SpaceTemplate,
      ]);
      press("Edit Work");
      type(input("name"), "Work");
      expect(host.textContent).toContain('Unknown harness "gone"');
      expect(button("Save").disabled).toBe(true);
    });
  });

  it("marks unavailable agents and offers the models of the chosen harness", async () => {
    const { select, choose, labels, press } = await setup([WORK]);
    press("Edit Work");
    const agents = await labels("agent");
    expect(agents).toEqual(["claude", "copilot (not found)"]);
    expect(await labels("model")).toEqual(["Default", "opus", "sonnet"]);
    await choose(select("agent"), "copilot (not found)");
    expect(await labels("model")).toEqual(["Default", "auto"]);
    expect(shown(select("model"))).toBe("Default");
  });

  it("exports one template and previews a template import", async () => {
    const { fixture, host, press } = await setup([WORK]);
    const bridge = TestBed.inject(TauriBridge);
    vi.spyOn(bridge, "pickSaveFile").mockResolvedValue("/tmp/work.json");
    vi.spyOn(bridge, "pickJsonFile").mockResolvedValue("/tmp/in.json");
    tauri.answer("settings_export", () => null);
    tauri.answer("settings_import_plan", () => ({
      added: [{ path: "spaceTemplates[Home]", after: { name: "Home" } }],
      changed: [],
      removed: [],
      invalid: [],
      skipped: [{ path: "theme", reason: "not a space template" }],
    }));
    const settle = async () => {
      await fixture.whenStable();
      await new Promise((resolve) => setTimeout(resolve));
      fixture.detectChanges();
    };
    press("Export Work");
    await settle();
    expect(tauri.calls("settings_export")).toEqual([{ path: "/tmp/work.json", template: "Work" }]);
    press("Import template…");
    await settle();
    expect(tauri.calls("settings_import_plan")).toEqual([
      { path: "/tmp/in.json", mode: "merge", scope: "template" },
    ]);
    const preview = host.querySelector('[aria-label="Import preview"]')!;
    expect(preview.textContent).toContain("spaceTemplates[Home]");
    // A template import merges by name: no merge/replace choice.
    expect(preview.querySelector('[aria-label="Import mode"]')).toBeNull();
  });

  it("fills the directory from the folder picker", async () => {
    const { fixture, input, press } = await setup([WORK]);
    vi.spyOn(TestBed.inject(TauriBridge), "pickDirectory").mockResolvedValue("/picked/dir");
    press("Edit Work");
    press("Browse…");
    await fixture.whenStable();
    await new Promise((resolve) => setTimeout(resolve));
    fixture.detectChanges();
    expect(input("dir").value).toBe("/picked/dir");
  });

  describe("layout", () => {
    it("starts from the built-in default and edits name and command", async () => {
      const { host, select, choose, type, saved, press } = await setup([WORK]);
      press("Edit Work");
      expect(host.querySelector("ol[aria-label='Panes of the template']")).toBeNull();
      await choose(select("layout"), "Built-in default");
      const rows = host.querySelectorAll(".pane-row");
      expect(rows).toHaveLength(2);
      type(rows[1].querySelector("input")!, "term");
      type(rows[1].querySelectorAll("input")[1], "htop");
      expect(shown(select("layout"))).toBe("Custom");
      await saved();
      const [call] = tauri.calls("set_space_templates") as {
        templates: { layout: unknown }[];
      }[];
      expect(call.templates[0].layout).toEqual({
        panes: [
          { name: "agent", command: "claude" },
          {
            name: "term",
            command: "htop",
            split: { from: "agent", direction: "down", ratio: 0.5 },
          },
        ],
      });
    });

    it("offers spaces.layout and the project presets of the directory", async () => {
      const { fixture, host, select, choose, labels, press } = await setup([WORK], {
        spacesLayout: { panes: [{ name: "mine", command: null, split: null }] },
      });
      press("Edit Work");
      await vi.waitFor(() => expect(tauri.calls("project_config")).toHaveLength(1));
      expect(tauri.calls("project_config")[0]).toEqual({ dir: "/home/jk/src" });
      await new Promise((resolve) => setTimeout(resolve));
      fixture.detectChanges();
      expect(await labels("layout")).toEqual([
        "None (spaces.layout or the built-in default)",
        "Built-in default",
        "New space layout",
        "Project preset: review",
      ]);
      await choose(select("layout"), "Project preset: review");
      expect(host.querySelector<HTMLInputElement>(".pane-row input")!.value).toBe("diff");
    });

    it("adds and removes panes, validates them and can go back to none", async () => {
      const { host, button, select, choose, type, press } = await setup([WORK]);
      press("Edit Work");
      await choose(select("layout"), "Built-in default");
      press("Add pane");
      expect(host.querySelectorAll(".pane-row")).toHaveLength(3);
      type(host.querySelectorAll(".pane-row")[2].querySelector("input")!, "agent");
      expect(host.textContent).toContain("Duplicate");
      expect(button("Save").disabled).toBe(true);
      press("Remove pane agent");
      expect(button("Save").disabled).toBe(false);
      await choose(select("layout"), "None (spaces.layout or the built-in default)");
      expect(host.querySelector(".pane-row")).toBeNull();
    });
  });

  describe("polish", () => {
    const SHARED = {
      panes: [
        { name: "claude", command: "claude", split: null },
        { name: "shell", command: null, split: null },
      ],
    };
    const cellText = (row: Element | null | undefined, cls: string) =>
      row?.querySelector(`.${cls}`)?.textContent?.replace(/\s+/g, " ").trim();

    it("shows the layout the default uses, labelled Default, not the template name", async () => {
      const { host } = await setup([DEFAULT_TEMPLATE], { spacesLayout: SHARED });
      const row = host.querySelector("[data-testid=default-template]");
      expect(row?.querySelector("strong")?.textContent).toBe("Default");
      expect(row?.textContent).not.toContain("default default");
      expect(cellText(row, "layout")).toBe("claude · shell (spaces.layout)");
    });

    it("shows the built-in default when the default has no spaces.layout", async () => {
      const { host } = await setup([DEFAULT_TEMPLATE]);
      const row = host.querySelector("[data-testid=default-template]");
      expect(cellText(row, "layout")).toBe("agent · shell (built-in)");
    });

    it("shows the default's own panes without a source", async () => {
      const own = { ...DEFAULT_TEMPLATE, layout: SHARED };
      const { host } = await setup([own], { spacesLayout: null });
      const row = host.querySelector("[data-testid=default-template]");
      expect(cellText(row, "layout")).toBe("claude · shell");
    });

    it("gives each template row its layout cell, from spaces.layout when it has none", async () => {
      const { host } = await setup([WORK], { spacesLayout: SHARED });
      const rows = host.querySelectorAll("li.template-row");
      expect(cellText(rows[1], "layout")).toBe("claude · shell (spaces.layout)");
    });

    it("puts the short hint before the list and the long explanation below it", async () => {
      const { host } = await setup([WORK, DEFAULT_TEMPLATE]);
      const text = host.textContent ?? "";
      const short = text.indexOf(
        "Every new space that no other template matches uses the default.",
      );
      const long = text.indexOf("A template gives a new space an agent");
      expect(short).toBeGreaterThan(-1);
      expect(short).toBeLessThan(text.indexOf("Work"));
      expect(long).toBeGreaterThan(text.indexOf("Work"));
    });

    it("renders the rows as grid cells in the order name, match, agent, layout, actions", async () => {
      const { host } = await setup([WORK]);
      const row = host.querySelector("li.template-row");
      const classes = [...(row?.children ?? [])].map(
        (c) => c.tagName.toLowerCase() + (c.className ? "." + c.className : ""),
      );
      expect(classes).toEqual(["strong", "span.path", "span.agent", "span.layout", "span.actions"]);
    });
  });

  it("shows the backend warnings about spaceTemplates only", async () => {
    const { host } = await setup([], {
      warnings: ["spaceTemplates[x].match needs dir or remote; ignored", "tasks: other"],
    });
    const alerts = [...host.querySelectorAll("[role=alert]")].map((a) => a.textContent?.trim());
    expect(alerts).toEqual(["spaceTemplates[x].match needs dir or remote; ignored"]);
  });

  describe("unsaved templates", () => {
    const comeBack = () => {
      const back = TestBed.createComponent(SpaceTemplatesEditor);
      back.detectChanges();
      return back.nativeElement as HTMLElement;
    };
    const nameOf = (page: HTMLElement) =>
      page.querySelector<HTMLInputElement>("[name=name]")?.value;

    it("keeps an unsaved template and its layout choice when the page is left", async () => {
      const { fixture, press, input, type, select, choose } = await setup([WORK]);
      press("Edit Work");
      type(input("name"), "Job");
      await choose(select("layout"), "Built-in default");
      fixture.destroy();
      const page = comeBack();
      expect(nameOf(page)).toBe("Job");
      expect(page.querySelectorAll('[aria-label="Panes of the template"] li')).toHaveLength(2);
      expect(shown(page.querySelector<HTMLElement>("hx-select[name=layout]")!)).toBe(
        "Built-in default",
      );
    });

    it("keeps one draft per template", async () => {
      const { press, input, type } = await setup([WORK, AZ]);
      press("Edit Work");
      type(input("name"), "Job");
      press("Edit Azure");
      expect(input("name").value).toBe("Azure");
      press("Edit Work");
      expect(input("name").value).toBe("Job");
    });

    it("keeps the open draft when another template is removed", async () => {
      const { fixture, press, input, type } = await setup([WORK, AZ]);
      press("Edit Azure");
      type(input("name"), "Cloud");
      press("Remove Work");
      await fixture.whenStable();
      fixture.destroy();
      const page = comeBack();
      expect(nameOf(page)).toBe("Cloud");
      expect(page.textContent).not.toContain("changed or removed since you started editing");
    });
  });
});
