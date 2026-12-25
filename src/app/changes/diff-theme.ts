/**
 * The CodeMirror theme as style rules over poimen's color tokens (`--term-*` on `<html>`, set by
 * `styles.css` and the color scheme), so a scheme or light/dark switch restyles it without a
 * rebuild. Added lines use the ANSI green, removed lines the ANSI red.
 */
export function diffThemeRules(): Record<string, Record<string, string>> {
  const tint = (color: string, share: number) =>
    `color-mix(in srgb, var(${color}) ${share}%, transparent)`;
  return {
    "&": {
      color: "var(--term-fg)",
      backgroundColor: "var(--term-bg)",
      height: "100%",
      fontSize: "var(--h-font-size-xs)",
    },
    ".cm-scroller": { fontFamily: "var(--font-mono)", overflow: "auto" },
    ".cm-content": { caretColor: "var(--term-cursor)" },
    "&.cm-focused": { outline: "none" },
    ".cm-gutters": {
      backgroundColor: "var(--term-bg)",
      color: "var(--term-ansi-8)",
      border: "none",
    },
    ".cm-activeLine, .cm-activeLineGutter": { backgroundColor: "transparent" },
    "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, ::selection":
      { backgroundColor: "var(--term-selection-bg)" },
    ".cm-insertedLine, .cm-changedLine": {
      backgroundColor: tint("--term-ansi-2", 14),
    },
    ".cm-deletedLine, .cm-deletedChunk": {
      backgroundColor: tint("--term-ansi-1", 14),
    },
    "ins.cm-insertedLine, ins.cm-changedText, .cm-insertedLine .cm-changedText": {
      backgroundColor: tint("--term-ansi-2", 32),
    },
    "del.cm-deletedLine, del, .cm-deletedLine .cm-changedText, .cm-deletedChunk .cm-changedText": {
      backgroundColor: tint("--term-ansi-1", 32),
    },
    ".cm-changedLineGutter": { background: "var(--term-ansi-2)" },
    ".cm-deletedLineGutter": { background: "var(--term-ansi-1)" },
    ".cm-collapsedLines": {
      color: "var(--term-ansi-8)",
      backgroundColor: "var(--term-bg)",
      cursor: "pointer",
    },
  };
}
