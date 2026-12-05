import { describe, expect, it } from "vitest";
import { bundled, contrast, mixSrgb } from "../core/color-scheme";
import { conflictThemeRules } from "./conflict-extension";

const AA = 4.5;

/** The share of `--term-ansi-N` a rule tints its background with. */
function tint(rule: string): { index: number; share: number } {
  const m = /color-mix\(in srgb, var\(--term-ansi-(\d+)\) (\d+)%/.exec(rule);
  if (!m) throw new Error(`no tint in ${rule}`);
  return { index: Number(m[1]), share: Number(m[2]) / 100 };
}

describe("conflict colors", () => {
  const rules = conflictThemeRules();
  const tinted = Object.entries(rules).filter(([, r]) => r["backgroundColor"]);

  it("uses only --term-* tokens", () => {
    for (const [, rule] of Object.entries(rules))
      for (const value of Object.values(rule)) expect(value).not.toMatch(/#[0-9a-f]{3,8}\b|rgb\(/i);
  });

  it("keeps the text readable on every tint in every bundled scheme", () => {
    for (const scheme of bundled.values())
      for (const [selector, rule] of tinted) {
        const { index, share } = tint(rule["backgroundColor"]!);
        const background = mixSrgb(scheme.ansi[index]!, scheme.background, share);
        // AA, or for a scheme whose own text is below it, 85 % of the plain background's ratio.
        const floor = Math.min(AA, contrast(scheme.foreground, scheme.background) * 0.85);
        expect(
          contrast(scheme.foreground, background),
          `${scheme.name} ${selector}`,
        ).toBeGreaterThanOrEqual(floor);
      }
  });
});
