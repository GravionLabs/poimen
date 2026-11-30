/** Mermaid theme variables, derived from the `--term-*` tokens of the active color scheme. */
export interface DiagramTheme {
  [variable: string]: string | boolean;
}

const HEX = /^#[0-9a-f]{6}$/i;

/** `amount` (0..1) of `color` over `base`, both `#rrggbb`. */
function mix(color: string, base: string, amount: number): string {
  const channel = (hex: string, i: number) => parseInt(hex.slice(1 + 2 * i, 3 + 2 * i), 16);
  return `#${[0, 1, 2]
    .map((i) => Math.round(channel(color, i) * amount + channel(base, i) * (1 - amount)))
    .map((v) => v.toString(16).padStart(2, "0"))
    .join("")}`;
}

/** Perceived brightness below the middle: the background is a dark one. */
function isDark(hex: string): boolean {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  return 0.299 * r + 0.587 * g + 0.114 * b < 128;
}

/**
 * The variables of Mermaid's `base` theme for the current tokens; `null` when background or
 * foreground is not a `#rrggbb` value (Mermaid's own colors are used then). Fills are tints of the
 * ANSI colors over the background, so the foreground stays readable on them in light and dark.
 */
export function diagramTheme(token: (name: string) => string): DiagramTheme | null {
  const bg = token("--term-bg");
  const fg = token("--term-fg");
  if (!HEX.test(bg) || !HEX.test(fg)) return null;
  const ansi = (n: number) => {
    const value = token(`--term-ansi-${n}`);
    return HEX.test(value) ? value : fg;
  };
  const tint = (n: number) => mix(ansi(n), bg, 0.18);
  return {
    darkMode: isDark(bg),
    background: bg,
    textColor: fg,
    lineColor: fg,
    edgeLabelBackground: bg,
    primaryColor: tint(4),
    primaryTextColor: fg,
    primaryBorderColor: ansi(4),
    secondaryColor: tint(5),
    secondaryTextColor: fg,
    secondaryBorderColor: ansi(5),
    tertiaryColor: tint(6),
    tertiaryTextColor: fg,
    tertiaryBorderColor: ansi(6),
    noteBkgColor: tint(3),
    noteTextColor: fg,
    noteBorderColor: ansi(3),
    errorBkgColor: tint(1),
    errorTextColor: fg,
  };
}
