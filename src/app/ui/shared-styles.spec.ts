import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const css = readFileSync("src/styles.css", "utf8").replace(/\/\*[\s\S]*?\*\//g, "");

/** The selector list and the declarations of the rule that has `selector` in its list. */
function ruleOf(selector: string): { selectors: string[]; body: string } {
  for (const [, list, body] of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const selectors = list.split(/,(?![^(]*\))/).map((s) => s.trim());
    if (selectors.includes(selector)) return { selectors, body };
  }
  throw new Error(`no rule for ${selector}`);
}

describe("shared rules of styles.css", () => {
  it("keeps the field labels in the size and weight of the text beside them", () => {
    const rule = ruleOf("hx-field.field > .hx-field-label");

    expect(rule.selectors).toEqual([
      "hx-field.field > .hx-field-label",
      "dialog.dialog .hx-field-label",
    ]);
    expect(rule.body).toMatch(/font-size:\s*inherit/);
    expect(rule.body).toMatch(/font-weight:\s*inherit/);
  });

  it("leaves the editor area its minimum width beside the space panel (#1424)", () => {
    const selector = ".hx-app-shell-body:has(> app-space-panel) > .hx-app-shell-main";
    const rule = ruleOf(selector);

    expect(rule.selectors).toEqual([selector]);
    expect(rule.body).toMatch(/min-width:\s*320px/);
  });
});
