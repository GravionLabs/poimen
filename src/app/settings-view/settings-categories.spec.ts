import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { allPages, filterGroups, findPage, matches } from "./settings-categories";

describe("settings categories", () => {
  it("has every label of the category list in its page template", () => {
    // The install button names its action in hooks-offer.ts.
    const html =
      readFileSync("src/app/settings-view/settings-view.html", "utf8") +
      readFileSync("src/app/settings-view/settings-view.ts", "utf8") +
      readFileSync("src/app/core/hooks-offer.ts", "utf8");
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
      for (const label of page.labels) {
        expect(source.toLowerCase(), `${page.id}: ${label}`).toContain(label.toLowerCase());
      }
    }
  });

  it("maps every existing section to one page under a group", () => {
    const tree = Object.fromEntries(
      filterGroups("").map((g) => [g.title, g.pages.map((p) => p.title)]),
    );
    expect(tree).toEqual({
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
    expect(findPage("appearance")).toBeNull();
    expect(allPages()).toHaveLength(13);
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
    expect(filterGroups("   ")).toHaveLength(3);
  });
});
