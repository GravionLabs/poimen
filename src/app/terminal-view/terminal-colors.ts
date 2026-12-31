/** The value of a CSS custom property of the theme. */
export function cssVar(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
}

const ANSI_NAMES = [
  "black",
  "red",
  "green",
  "yellow",
  "blue",
  "magenta",
  "cyan",
  "white",
  "brightBlack",
  "brightRed",
  "brightGreen",
  "brightYellow",
  "brightBlue",
  "brightMagenta",
  "brightCyan",
  "brightWhite",
] as const;

/** The 16 ANSI colors: Ghostty's `palette` entries over `--term-ansi-0..15`; a missing token leaves xterm's default. */
export function ansiColors(
  palette: readonly (string | null)[] = [],
): Partial<Record<(typeof ANSI_NAMES)[number], string>> {
  const colors: Partial<Record<(typeof ANSI_NAMES)[number], string>> = {};
  ANSI_NAMES.forEach((name, i) => {
    const value = palette[i] || cssVar(`--term-ansi-${i}`);
    if (value) colors[name] = value;
  });
  return colors;
}
