// @vitest-environment jsdom
import type { TemplateRef } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import {
  HX_SETTINGS_PAGE_APPEARANCE,
  HxSettingsRegistry,
  hxFilterSettings,
  type HxCustomSettingItem,
} from "@gravionlabs/helix-desktop";
import { beforeAll, beforeEach, describe, expect, it } from "vitest";
import { allPages } from "./settings-categories";
import { registerSettingsPages } from "./settings-pages";

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

describe("registerSettingsPages", () => {
  const template = {} as TemplateRef<unknown>;
  let registry: HxSettingsRegistry;

  beforeEach(() => {
    TestBed.resetTestingModule();
    registry = TestBed.inject(HxSettingsRegistry);
  });

  it("adds the Export & import page to the General group", () => {
    registerSettingsPages(registry, () => template);
    const tree = registry.groups().map((g) => [g.title, g.pages.map((p) => p.id)]);
    expect(tree).toEqual([
      ["Appearance & Behavior", []],
      ["General", ["transfer"]],
    ]);
  });

  it("gives every page one custom item with the page id and the former labels as keywords", () => {
    registerSettingsPages(registry, () => template);
    for (const page of allPages()) {
      const sections = registry.resolve(page.id)!.sections();
      expect(sections).toHaveLength(1);
      const [item] = sections[0].items as HxCustomSettingItem[];
      expect(sections[0].items).toHaveLength(1);
      expect(item).toMatchObject({
        id: page.id,
        kind: "custom",
        keywords: page.labels,
      });
      expect(item.template).toBe(template);
    }
  });

  it("finds a page by a former label", () => {
    registerSettingsPages(registry, () => template);
    const found = hxFilterSettings(registry.groups(), "Import settings");
    expect(found.flatMap((g) => g.pages.map((p) => p.id))).toEqual(["transfer"]);
  });

  it("leaves helix's Appearance page in place", () => {
    const appearance = {
      id: HX_SETTINGS_PAGE_APPEARANCE,
      group: "appearance-behavior",
      title: "Appearance",
      sections: () => [],
    };
    registry.registerPage(appearance);
    registerSettingsPages(registry, () => template);
    expect(registry.groups()[0].pages).toEqual([appearance]);
  });

  it("resolves the retired page ids", () => {
    registry.registerPage({
      id: HX_SETTINGS_PAGE_APPEARANCE,
      group: "appearance-behavior",
      title: "Appearance",
      sections: () => [],
    });
    registerSettingsPages(registry, () => template);
    registry.registerGroup({ id: "backend", title: "Backend", order: 200 });
    registry.registerPage({ id: "server", group: "backend", title: "Server", sections: () => [] });
    registry.registerGroup({ id: "workspace", title: "Workspace", order: 100 });
    registry.registerPage({
      id: "layouts",
      group: "workspace",
      title: "Layouts",
      sections: () => [],
    });
    expect(registry.resolve("color-scheme")?.id).toBe("appearance");
    expect(registry.resolve("herdr")?.id).toBe("server");
    expect(registry.resolve("space-layout")?.id).toBe("layouts");
  });

  it("removes its pages again", () => {
    const remove = registerSettingsPages(registry, () => template);
    remove();
    expect(registry.groups().flatMap((g) => g.pages)).toEqual([]);
    expect(registry.groups().map((g) => g.id)).toEqual(["appearance-behavior", "general"]);
  });
});
