import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { bundled, contrast, deriveTokens, mixSrgb } from "../core/color-scheme";

describe("flow theme", () => {
  // The selectors of the @foblex/flow theme beat some of `hx-flow`'s: a node would lose its left
  // stripe, a line label its colors. The package brings its own styles.
  it("is not part of the global build styles", () => {
    const config = JSON.parse(readFileSync("angular.json", "utf8")) as {
      projects: Record<string, { architect: { build: { options: { styles: string[] } } } }>;
    };
    const styles = Object.values(config.projects).flatMap(
      (project) => project.architect.build.options.styles,
    );
    expect(styles.filter((style) => style.includes("@foblex/flow"))).toEqual([]);
  });
});

describe("flow kind words", () => {
  const tokens = readFileSync("node_modules/@gravionlabs/helix-ui/tokens.css", "utf8");
  const palette = (name: string) => new RegExp(`${name}:(#[0-9a-f]{6})`).exec(tokens)![1]!;
  const css = readFileSync("src/app/bottom-panel/flow-view.css", "utf8");
  const share = Number(/var\(--hx-flow-tone\) (\d+)%, var\(--h-text-color\)/.exec(css)![1]) / 100;

  it("reaches AA on a node in every bundled scheme", () => {
    const low: string[] = [];
    for (const scheme of bundled.values()) {
      const t = deriveTokens(scheme);
      const ground = t["--h-content-background"]!;
      // As `light-dark()` in the package picks the shade of a tone; a neutral word has the text color.
      const shade = contrast(ground, "#000000") > contrast(ground, "#ffffff") ? 700 : 300;
      const tones = ["violet", "teal", "blue", "orange"].map((hue) =>
        palette(`--h-${hue}-${shade}`),
      );
      for (const tone of tones) {
        const word = mixSrgb(tone, t["--h-text-color"]!, share);
        if (contrast(word, ground) < 4.5) low.push(`${scheme.name} ${tone}`);
      }
    }
    expect(low).toEqual([]);
  });
});
