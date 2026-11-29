import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { allPages, filterGroups, findPage, matches } from "./settings-categories";

describe("settings categories", () => {
  it("has every label of the category list in its page template", () => {
    const html = readFileSync("src/app/settings-view/settings-view.html", "utf8");
    for (const page of allPages()) {
      for (const label of page.labels) {
        expect(html.toLowerCase(), `${page.id}: ${label}`).toContain(label.toLowerCase());
      }
    }
  });

  it("maps every existing section to one page under a group", () => {
    const tree = Object.fromEntries(
      filterGroups("").map((g) => [g.title, g.pages.map((p) => p.title)]),
    );
    expect(tree).toEqual({ General: ["Export & import"] });
  });

  it("finds a page with its group, or null", () => {
    expect(findPage("transfer")?.group.title).toBe("General");
    expect(findPage("nope")).toBeNull();
    expect(findPage(null)).toBeNull();
    expect(findPage("server")).toBeNull();
    expect(allPages()).toHaveLength(1);
  });

  it("matches ignoring case and surrounding blanks; an empty query matches nothing", () => {
    expect(matches("Show hidden folders", "  HIDDEN ")).toBe(true);
    expect(matches("Show hidden folders", "")).toBe(false);
    expect(matches("Show hidden folders", "visible")).toBe(false);
  });

  it("filters by page title, keeping the group", () => {
    expect(filterGroups("export").map((g) => [g.title, g.pages.map((p) => p.id)])).toEqual([
      ["General", ["transfer"]],
    ]);
  });

  it("filters by the label of a setting", () => {
    expect(filterGroups("import settings").flatMap((g) => g.pages.map((p) => p.id))).toEqual([
      "transfer",
    ]);
  });

  it("hides groups without a match and returns all for a blank query", () => {
    expect(filterGroups("zzz")).toEqual([]);
    expect(filterGroups("   ")).toHaveLength(1);
  });
});
