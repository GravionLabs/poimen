import { describe, expect, it } from "vitest";
import { diagramTheme } from "./diagram-theme";

const tokens = (bg: string, fg: string) => {
  const map: Record<string, string> = {
    "--term-bg": bg,
    "--term-fg": fg,
    "--term-ansi-4": "#0000ff",
  };
  return (name: string) => map[name] ?? "";
};

describe("diagramTheme", () => {
  it("derives the colors from the tokens", () => {
    const theme = diagramTheme(tokens("#000000", "#ffffff"))!;
    expect(theme["darkMode"]).toBe(true);
    expect(theme["background"]).toBe("#000000");
    expect(theme["primaryTextColor"]).toBe("#ffffff");
    expect(theme["primaryBorderColor"]).toBe("#0000ff");
    // 18 % blue over black.
    expect(theme["primaryColor"]).toBe("#00002e");
    // A missing ANSI token falls back to the foreground.
    expect(theme["secondaryBorderColor"]).toBe("#ffffff");
  });

  it("is light on a light background", () => {
    expect(diagramTheme(tokens("#ffffff", "#000000"))!["darkMode"]).toBe(false);
  });

  it("is null without usable background and foreground", () => {
    expect(diagramTheme(() => "")).toBeNull();
    expect(diagramTheme(tokens("black", "#ffffff"))).toBeNull();
  });
});
