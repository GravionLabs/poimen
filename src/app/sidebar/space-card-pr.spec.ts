import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { bundled, contrast, deriveTokens, mixSrgb } from "../core/color-scheme";

// The check tint of the pull request chip (#1431): theme tokens only, readable in the schemes.
const css = readFileSync("src/app/sidebar/space-card.css", "utf8");
const tones = { passing: "--term-ansi-2", failing: "--term-ansi-1", pending: "--term-ansi-3" };
const share = (pattern: RegExp) => {
  const found = pattern.exec(css);
  if (!found) throw new Error(`tint missing: ${pattern}`);
  return Number(found[1]) / 100;
};
const text = share(/\n\s*color: color-mix\(in srgb, var\(--check-tone\) (\d+)%/);
const back = share(/background: color-mix\(in srgb, var\(--check-tone\) (\d+)%/);

describe("space card pull request tint", () => {
  it.each(Object.entries(tones))("tints %s checks with a theme token", (checks, token) => {
    expect(css).toContain(`.pr-link[data-checks="${checks}"] {\n  --check-tone: var(${token});`);
  });

  it.each(["poimen-light", "poimen-dark", "dracula", "one-light", "tokyo-night"])(
    "keeps the number at AA on the tint in %s",
    (name) => {
      const scheme = bundled.get(name);
      if (!scheme) throw new Error(`scheme ${name} missing`);
      const t: Record<string, string> = deriveTokens(scheme);
      for (const token of Object.values(tones)) {
        const bg = mixSrgb(t[token], t["--h-content-background"], back);
        const fg = mixSrgb(t[token], t["--h-text-color"], text);
        expect(contrast(fg, bg)).toBeGreaterThanOrEqual(4.5);
      }
    },
  );
});
