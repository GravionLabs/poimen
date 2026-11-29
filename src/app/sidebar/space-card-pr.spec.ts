import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { appearance, bundled, contrast, deriveTokens, mixSrgb } from "../core/color-scheme";
import { helixTokens, paint } from "../ui/css-paint.mock";

// The pull request chip (#1431): theme tokens only, readable in every bundled scheme.
const css = readFileSync("src/app/sidebar/space-card.css", "utf8");
const tones = {
  passing: "--term-ansi-2",
  failing: "--term-ansi-1",
  pending: "--term-ansi-3",
};
const found = /--check-ring: color-mix\(in srgb, var\(--check-tone\) (\d+)%/.exec(css);
const share = Number(found?.[1]) / 100;
const { light, dark } = helixTokens();

describe("space card pull request tint", () => {
  it.each(Object.entries(tones))("tints %s checks with a theme token", (checks, token) => {
    expect(css).toContain(`.pr-chip[data-checks="${checks}"] {\n  --check-tone: var(${token});`);
  });

  it("draws the chip opaque on its container, with the number in the text color", () => {
    const rule = /\n\.pr-chip \{([^}]*)\}/.exec(css)?.[1];
    expect(rule).toContain("background: var(--h-content-background);");
    const styles = readFileSync("src/styles.css", "utf8");
    expect(styles).toContain("--h-button-text-secondary-color: var(--h-text-color);");
  });

  it("leaves the paint of the button to Helix", () => {
    const rules = [...css.matchAll(/([^{}]*\.pr-link[^{}]*)\{([^}]*)\}/g)];
    expect(rules.length).toBeGreaterThan(0);
    for (const [, selector, body] of rules) {
      expect(body, selector.trim()).not.toMatch(
        /(?<![-\w])(background|color|box-shadow|border(-radius)?|text-decoration)\s*:/,
      );
    }
  });

  it.each([...bundled.keys()])("keeps the number at AA and the check icon at 3:1 in %s", (name) => {
    const scheme = bundled.get(name)!;
    const derived: Record<string, string> = deriveTokens(scheme);
    const vars = {
      ...(appearance(scheme) === "dark" ? dark : light),
      ...derived,
    };
    const ground = derived["--h-content-background"];
    const text = paint("var(--h-text-color)", vars, ground);
    expect(contrast(text, ground)).toBeGreaterThanOrEqual(4.5);
    for (const token of Object.values(tones)) {
      const icon = mixSrgb(derived[token], text, share);
      expect(contrast(icon, ground), token).toBeGreaterThanOrEqual(3);
    }
  });
});
