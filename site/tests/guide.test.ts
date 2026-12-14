import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { guideSidebar } from "../guide-sidebar";

const site = join(import.meta.dirname, "..");
const pages = readdirSync(join(site, "guide"), { recursive: true, encoding: "utf8" })
  .map((f) => f.replaceAll("\\", "/"))
  .filter((f) => f.endsWith(".md"));

const links = guideSidebar.flatMap((group) => group.items.map((item) => item.link));

describe("the guide", () => {
  it("has every page in the sidebar, and no other", () => {
    const expected = pages.map(
      (f) => `/guide/${f.replace(/(^|\/)index\.md$/, "$1").replace(/\.md$/, "")}`,
    );
    expect([...links].sort()).toEqual(expected.sort());
  });

  it("lists no page twice", () => {
    expect(new Set(links).size).toBe(links.length);
  });

  it.each(pages)("%s shows a screenshot", (file) => {
    expect(readFileSync(join(site, "guide", file), "utf8")).toContain("<Screenshot ");
  });
});
