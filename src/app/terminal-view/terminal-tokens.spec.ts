import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

describe("terminal theme tokens", () => {
  const css = readFileSync("src/styles/literal-colors.css", "utf8");
  const block = (selector: string) =>
    new RegExp(`${selector.replace(".", "\\.")}\\s*\\{([^}]*)\\}`).exec(css)![1];
  const token = (selector: string, name: string) =>
    new RegExp(`${name}:\\s*(#[0-9a-f]{6})`, "i").exec(block(selector))?.[1];

  it("defines the terminal tokens (also the tab-bar background) for light and dark", () => {
    expect(token(":root", "--term-bg")).toBe("#fbfbf9");
    expect(token(":root", "--term-fg")).toBe("#26272a");
    expect(token(":root.app-dark", "--term-bg")).toBe("#111214");
    expect(token(":root.app-dark", "--term-fg")).toBe("#e4e4e0");
  });

  it("defines 16 ANSI colors, cursor and selection tokens for light and dark", () => {
    for (const selector of [":root", ":root.app-dark"]) {
      for (let i = 0; i < 16; i++) expect(token(selector, `--term-ansi-${i}`)).toBeDefined();
      for (const name of ["--term-cursor", "--term-selection-bg", "--term-selection-fg"]) {
        expect(token(selector, name)).toBeDefined();
      }
    }
    expect(token(":root", "--term-ansi-1")).not.toBe(token(":root.app-dark", "--term-ansi-1"));
  });
});
