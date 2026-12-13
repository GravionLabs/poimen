import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

/**
 * Rows are `hx-list-row` in an `hx-list` (#1363, `docs/agents/frontend/forms-and-rows.md`): the palettes and the
 * pickers build no row styles of their own. A sidebar row that Helix cannot express is counted by the
 * `hand-built-rows` ratchet.
 */
const LISTS = [
  "src/app/command-palette/command-palette",
  "src/app/jump-palette/jump-palette",
  "src/app/agent-picker/agent-picker",
  "src/app/pane-editor/quick-open",
  "src/app/github/chip-picker/chip-picker",
];

describe("list rows", () => {
  it.each(LISTS)("%s renders its rows with hx-list and hx-list-row", (path) => {
    const html = readFileSync(`${path}.html`, "utf8");
    expect(html).toMatch(/<hx-list\b/);
    expect(html).toMatch(/<button\s+hx-list-row\b/);
    expect(html).not.toMatch(/<li\b(?![^>]*class="(chip|none)")/);
    const ts = readFileSync(`${path}.ts`, "utf8");
    expect(ts).toMatch(/imports: \[[^\]]*HxList,\s*HxListRow\b/);
  });

  it("the chip picker has no row styles", () => {
    const css = readFileSync("src/app/github/chip-picker/chip-picker.css", "utf8");
    expect(css).not.toMatch(/hx-list-row|li button|\.options button/);
  });
});
