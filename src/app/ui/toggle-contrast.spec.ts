import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { appearance, bundled, contrast, deriveTokens } from "../core/color-scheme";
import { helixTokens, paint } from "./css-paint.mock";

/**
 * `hx-toggle-button` and `hx-select-button` (#1831) in every bundled scheme and in the default look:
 * the label reaches AA set and unset, at rest and on hover, and the accent border of a set one and
 * the focus ring reach 3:1. Both controls read the `--h-togglebutton-*` tokens, and so does the rule
 * of the other set filters (`.app-filter-set`, #1832).
 */
const { light, dark } = helixTokens();
const styles = readFileSync("src/styles.css", "utf8");

/** The background of a set toggle on hover is a rule of `src/styles.css`, not a token. */
const setHover =
  /\.hx-toggle-button-checked \.hx-toggle-button-control:not\(:disabled\):hover\s*\{\s*background:\s*([^;]+);/.exec(
    styles,
  )![1];

/** A badge inside a set filter button, such as "current" of a milestone, lies on the tint of it. */
const setBadge = /\.hx-button\.app-filter-set \.badge\s*\{\s*background:\s*([^;]+);/.exec(
  styles,
)![1];

/** The CSS outside every `@layer` block, without comments. */
function unlayered(css: string): string {
  let out = "";
  let depth = 0;
  for (const part of css.replace(/\/\*[\s\S]*?\*\//g, "").split(/(@layer[^;{}]*\{|\{|\})/)) {
    const opensLayer = /^@layer[^;]*\{$/.test(part);
    if (depth === 0 && !opensLayer) out += part;
    else if (opensLayer || part === "{") depth++;
    else if (part === "}") depth--;
  }
  return out;
}

describe("the rule of a set filter (#1832)", () => {
  const rule = (selector: string) =>
    styles
      .slice(styles.indexOf(`${selector} {`))
      .split("}")[0]
      .split("{")[1];

  it("reads the tokens of a set toggle button, so the contrast below holds for it", () => {
    expect(rule(".hx-select.app-filter-set").trim().split(/\n\s*/)).toEqual([
      "border-color: var(--h-togglebutton-checked-border-color);",
      "background: var(--h-togglebutton-checked-background);",
      "color: var(--h-togglebutton-checked-color);",
    ]);
    expect(rule(".hx-button.app-filter-set :is(.hint, .add, .del, .badge)")).toContain(
      "color: var(--h-togglebutton-checked-color);",
    );
    expect(styles).toContain(".hx-button.app-filter-set:not(:disabled):hover,\n.hx-toggle-button");
  });

  /*
   * helix-ui's hover and press rules set another border and are more specific. They lose only
   * because they are in a cascade layer and the rule of a set filter is in none.
   */
  it("keeps its border on hover: helix styles buttons and selects in a layer, the app in none", () => {
    const helix = readFileSync("node_modules/@gravionlabs/helix-ui/styles.css", "utf8");
    expect(helix).toContain(".hx-select:not(.hx-select-disabled):hover");
    expect(unlayered(helix)).not.toMatch(/\.hx-(button|select)/);
    expect(unlayered(styles)).toContain(".hx-select.app-filter-set {");
  });

  it("draws the focus ring of a set select on keyboard focus only, not while its list is open", () => {
    const rings = [...styles.matchAll(/([^{}]+)\{[^{}]*var\(--h-focus-ring-[^{}]*\}/g)]
      .flatMap(([, selectors]) => selectors.replace(/\/\*[\s\S]*?\*\//g, "").split(","))
      .map((selector) => selector.trim());
    expect(rings).toContain(".hx-select.app-filter-set:has(.hx-select-trigger:focus-visible)");
    expect(rings.filter((selector) => !selector.includes(":focus-visible"))).toEqual([]);
  });
});

const LOOKS = [
  ...[...bundled].map(([name, scheme]) => ({
    name,
    vars: { ...(appearance(scheme) === "dark" ? dark : light), ...deriveTokens(scheme) },
  })),
  { name: "the default light look", vars: { ...light } },
  { name: "the default dark look", vars: { ...dark } },
];

describe.each(LOOKS)("toggle and select buttons in $name", ({ vars }) => {
  // `--app-ground` and the content background are tokens of every look.
  const ground = paint("var(--h-content-background)", vars, "#000000");
  const value = (css: string) => paint(css, vars, ground);
  const token = (key: string) => value(`var(--h-togglebutton-${key})`);

  it.each([
    ["unset", "color", "var(--h-togglebutton-background)"],
    ["unset hover", "hover-color", "var(--h-togglebutton-hover-background)"],
    ["set", "checked-color", "var(--h-togglebutton-checked-background)"],
    ["set hover", "checked-color", setHover],
  ])("%s: label at AA", (_, color, background) => {
    expect(contrast(token(color), value(background))).toBeGreaterThanOrEqual(4.5);
  });

  it.each([
    ["set", "var(--h-togglebutton-checked-background)"],
    ["set hover", setHover],
  ])("%s: a badge inside at AA", (_, background) => {
    const badge = paint(setBadge, vars, value(background));
    expect(contrast(token("checked-color"), badge)).toBeGreaterThanOrEqual(4.5);
  });

  it.each(["checked-border-color", "focus-ring-color"])("%s stands out at 3:1", (key) => {
    for (const surface of [ground, value("var(--app-ground)")]) {
      expect(contrast(token(key), surface)).toBeGreaterThanOrEqual(3);
    }
  });

  it("tells a set one from an unset one by more than its border", () => {
    expect(token("checked-background")).not.toBe(token("background"));
    expect(value(setHover)).not.toBe(token("hover-background"));
    expect(token("content-checked-background")).toBe(ground);
  });
});
