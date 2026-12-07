import type { TemplateRef } from "@angular/core";
import { describe, expect, it } from "vitest";
import {
  ACTIVITY_ENTRIES,
  SIDEBAR_VIEW_IDS,
  activeActivityId,
  activityItems,
  isTabView,
  tabOf,
} from "./activity-items";
import { AGENTS_TAB, DELIVER_TAB, GITHUB_TAB, SCRIPTS_TAB, SETTINGS_TAB } from "./editor-tabs";

const tpl = (name: string) => ({ name }) as unknown as TemplateRef<unknown>;
const icons = Object.fromEntries(ACTIVITY_ENTRIES.map((e) => [e.id, tpl(e.id)]));

describe("activityItems", () => {
  const items = activityItems(icons);

  it("offers Spaces, Explorer and Notifications first, as views", () => {
    expect(items.slice(0, 3)).toMatchObject([
      { id: "spaces", label: "Spaces", kind: "view", position: "top" },
      { id: "explorer", label: "Explorer", kind: "view", position: "top" },
      { id: "notifications", label: "Notifications", kind: "view", position: "top" },
    ]);
  });

  it("makes GitHub and Runs actions", () => {
    expect(items.find((i) => i.id === "github")).toMatchObject({ kind: "action", position: "top" });
    expect(items.find((i) => i.id === "deliver")).toMatchObject({
      label: "Runs",
      kind: "action",
    });
  });

  it("offers Scripts as an action that opens the scripts tab, after Runs", () => {
    const ids = items.map((i) => i.id);
    expect(ids.indexOf("scripts")).toBe(ids.indexOf("deliver") + 1);
    expect(items.find((i) => i.id === "scripts")).toMatchObject({
      label: "Scripts",
      kind: "action",
      position: "top",
    });
    expect(tabOf("scripts")).toBe("scripts");
  });

  it("offers Agents as an action that opens the agents tab, with the counts as its label", () => {
    expect(items.find((i) => i.id === "agents")).toMatchObject({
      label: "Agents",
      kind: "action",
      position: "top",
    });
    expect(tabOf("agents")).toBe("agents");
    const counted = activityItems(icons, { agents: "Agents: 1 needs you · 0 working" });
    expect(counted.find((i) => i.id === "agents")?.label).toBe("Agents: 1 needs you · 0 working");
    expect(counted.find((i) => i.id === "github")?.label).toBe("GitHub");
  });

  it("puts Settings at the bottom as an action", () => {
    expect(items.at(-1)).toMatchObject({ id: "settings", kind: "action", position: "bottom" });
  });

  it("passes the icon templates and has unique ids", () => {
    for (const item of items) expect(item.icon).toBe(icons[item.id]);
    expect(new Set(items.map((i) => i.id)).size).toBe(items.length);
  });

  it("skips an entry without a template", () => {
    expect(activityItems({}).length).toBe(0);
  });
});

describe("tabOf and SIDEBAR_VIEW_IDS", () => {
  it("names the tab of an action and none for a view", () => {
    expect(tabOf("github")).toBe("github");
    expect(tabOf("deliver")).toBe("deliver");
    expect(tabOf("settings")).toBe("settings");
    expect(tabOf("spaces")).toBeUndefined();
    expect(tabOf("nope")).toBeUndefined();
  });

  it("lists the sidebar views", () => {
    expect(SIDEBAR_VIEW_IDS).toEqual(["spaces", "explorer", "notifications"]);
  });
});

describe("activeActivityId and isTabView", () => {
  it("highlights the item of each active tab view", () => {
    expect(activeActivityId("notifications", AGENTS_TAB)).toBe("agents");
    expect(activeActivityId("notifications", GITHUB_TAB)).toBe("github");
    expect(activeActivityId("notifications", DELIVER_TAB)).toBe("deliver");
    expect(activeActivityId("notifications", SCRIPTS_TAB)).toBe("scripts");
    expect(activeActivityId("notifications", SETTINGS_TAB)).toBe("settings");
    expect(isTabView(GITHUB_TAB)).toBe(true);
  });

  it("highlights the sidebar view for a pane tab, a file tab and no tab", () => {
    expect(activeActivityId("notifications", "poimen:pane-1")).toBe("notifications");
    expect(activeActivityId("explorer", null)).toBe("explorer");
    expect(isTabView("poimen:pane-1")).toBe(false);
    expect(isTabView(null)).toBe(false);
    expect(isTabView("constructor")).toBe(false);
  });
});
