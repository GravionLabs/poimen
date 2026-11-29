import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import {
  allPages,
  DEFAULT_SETTINGS_PAGE,
  filterGroups,
  findPage,
  matches,
} from "./settings-categories";

describe("settings categories", () => {
  it("has every label of the category list in its page template", () => {
    // Option labels such as the theme's Light/Dark/System live in the component's option lists.
    // The install button names its action in hooks-offer.ts; the scheme list headings are
    // composed in the template ("Dark" or "Light", then " schemes").
    const html =
      readFileSync("src/app/settings-view/settings-view.html", "utf8") +
      readFileSync("src/app/settings-view/settings-view.ts", "utf8") +
      readFileSync("src/app/core/hooks-offer.ts", "utf8");
    const composed = new Set(["Dark schemes", "Light schemes"]);
    const layouts =
      readFileSync("src/app/settings-view/layouts-editor.html", "utf8") +
      readFileSync("src/app/settings-view/layout-tabs-editor.html", "utf8");
    const machinesPage = readFileSync("src/app/machines-page/machines-page.ts", "utf8");
    const read = (name: string) => readFileSync(`src/app/settings-view/${name}.html`, "utf8");
    const sources: Record<string, string> = {
      layouts,
      spaces: read("space-templates-editor"),
      machines: machinesPage,
      snippets: read("snippets-editor"),
      palette: read("palette-editor"),
      schedules: read("schedules-editor"),
      keyboard: read("shortcuts-editor"),
      notifications: read("notifications-page"),
    };
    for (const page of allPages()) {
      const source = sources[page.id] ?? html;
      for (const label of page.labels.filter((l) => !composed.has(l))) {
        expect(source.toLowerCase(), `${page.id}: ${label}`).toContain(label.toLowerCase());
      }
    }
  });

  it("maps every existing section to one page under a group", () => {
    const tree = Object.fromEntries(
      filterGroups("").map((g) => [g.title, g.pages.map((p) => p.title)]),
    );
    expect(tree).toEqual({
      "Appearance & Behavior": ["Appearance"],
      Workspace: [
        "Explorer",
        "Templates",
        "Layouts",
        "Snippets",
        "Palette",
        "Schedules",
        "Keyboard",
        "Trusted projects",
      ],
      Backend: ["Server", "Notifications", "Machines", "Agents"],
      General: ["Export & import"],
    });
  });

  it("finds a page with its group, or null", () => {
    expect(findPage("server")?.group.title).toBe("Backend");
    expect(findPage("nope")).toBeNull();
    expect(findPage(null)).toBeNull();
    expect(findPage(DEFAULT_SETTINGS_PAGE)?.page.title).toBe("Appearance");
    expect(allPages()).toHaveLength(14);
  });

  it("finds the scheme settings on the appearance page", () => {
    expect(filterGroups("single scheme").flatMap((g) => g.pages.map((p) => p.id))).toEqual([
      "appearance",
    ]);
    expect(filterGroups("dark schemes").flatMap((g) => g.pages.map((p) => p.id))).toEqual([
      "appearance",
    ]);
  });

  it("finds the spaces page by template, space and agent", () => {
    for (const query of ["template", "space", "agent"]) {
      expect(
        filterGroups(query).flatMap((g) => g.pages.map((p) => p.id)),
        query,
      ).toContain("spaces");
    }
  });

  it("matches ignoring case and surrounding blanks; an empty query matches nothing", () => {
    expect(matches("Show hidden folders", "  HIDDEN ")).toBe(true);
    expect(matches("Show hidden folders", "")).toBe(false);
    expect(matches("Show hidden folders", "visible")).toBe(false);
  });

  it("filters by page title, keeping the group", () => {
    expect(filterGroups("trusted").map((g) => [g.title, g.pages.map((p) => p.id)])).toEqual([
      ["Workspace", ["trusted-projects"]],
    ]);
  });

  it("finds the export and import page", () => {
    expect(filterGroups("import settings").flatMap((g) => g.pages.map((p) => p.id))).toEqual([
      "transfer",
    ]);
  });

  it("filters by the label of a setting", () => {
    expect(filterGroups("hidden folders").flatMap((g) => g.pages.map((p) => p.id))).toEqual([
      "explorer",
    ]);
  });

  it("hides groups without a match and returns all for a blank query", () => {
    expect(filterGroups("zzz")).toEqual([]);
    expect(filterGroups("   ")).toHaveLength(4);
  });
});
