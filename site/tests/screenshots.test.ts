import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

const site = join(import.meta.dirname, "..");
const pages = readdirSync(site, { recursive: true, encoding: "utf8" })
  .map((f) => f.replaceAll("\\", "/"))
  .filter((f) => f.endsWith(".md") && !f.includes("node_modules") && !f.startsWith("public/") && !f.startsWith("dist/"));

/** The `src` and `light` files of every `<Screenshot>` of a page. */
function pictures(page: string): string[] {
  const text = readFileSync(join(site, page), "utf8");
  return [...text.matchAll(/<Screenshot\b[^>]*>/g)].flatMap((tag) =>
    [...tag[0].matchAll(/\b(?:src|light)="([^"]+)"/g)].map((m) => m[1]),
  );
}

// The build checks links, not the pictures of a component: a missing file would show as a broken image.
describe("screenshots of the pages", () => {
  it("the home page shows screenshots", () => {
    expect(pictures("index.md").length).toBeGreaterThan(0);
  });

  it.each(pages)("%s names only pictures that exist in public/screenshots", (page) => {
    const missing = pictures(page).filter((f) => !existsSync(join(site, "public/screenshots", f)));
    expect(missing).toEqual([]);
  });

  it.each(pages)("%s gives every screenshot a dark and a light picture and an alt text", (page) => {
    const text = readFileSync(join(site, page), "utf8");
    for (const tag of text.match(/<Screenshot\b[^>]*>/g) ?? []) {
      expect(tag).toMatch(/\bsrc="[^"]+-dark\.png"/);
      expect(tag).toMatch(/\blight="[^"]+-light\.png"/);
      expect(tag).toMatch(/\balt="[^"]+"/);
    }
  });
});
