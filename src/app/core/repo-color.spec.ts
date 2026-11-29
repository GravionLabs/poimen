import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import {
  REPO_COLORS,
  derivedRepoColor,
  parseRepoColors,
  repoColor,
  repoColorToken,
  withRepoColor,
} from "./repo-color";
import { parseSettings } from "./settings";

describe("repository color derivation (#1433)", () => {
  it("is stable for a common dir and one of the palette", () => {
    const color = derivedRepoColor("/src/a/.git");
    expect(REPO_COLORS).toContain(color);
    expect(derivedRepoColor("/src/a/.git")).toBe(color);
  });

  it("spreads repositories over the whole palette", () => {
    const seen = new Set(
      Array.from({ length: 60 }, (_, i) => derivedRepoColor(`/src/repo-${i}/.git`)),
    );
    expect(seen.size).toBe(REPO_COLORS.length);
  });

  it("prefers the user's choice, only for that repository", () => {
    const chosen = withRepoColor({}, "/a/.git", "pink");
    expect(repoColor("/a/.git", chosen)).toBe("pink");
    expect(repoColor("/b/.git", chosen)).toBe(derivedRepoColor("/b/.git"));
    expect(withRepoColor(chosen, "/a/.git", null)).toEqual({});
    expect(repoColor("constructor", {})).toBe(derivedRepoColor("constructor"));
  });

  it("reads repoColors of the settings and drops invalid entries", () => {
    expect(parseRepoColors({ "/a": "teal", "/b": "red", "/c": 2 })).toEqual({ "/a": "teal" });
    expect(parseRepoColors([])).toEqual({});
    expect(parseSettings({ repoColors: { "/a": "cyan" } }).repoColors).toEqual({ "/a": "cyan" });
    expect(parseSettings({}).repoColors).toEqual({});
  });

  it("gives every color its own theme token, which both themes define", () => {
    const styles = readFileSync("src/styles.css", "utf8");
    REPO_COLORS.forEach((color, slot) => {
      expect(repoColorToken(color)).toBe(`var(--origin-${slot})`);
      expect(styles.match(new RegExp(`--origin-${slot}:`, "g"))).toHaveLength(2);
    });
  });
});
