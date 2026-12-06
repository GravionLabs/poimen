import { RangeSetBuilder, type Extension } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, type DecorationSet } from "@codemirror/view";
import { parseConflicts, type Conflict } from "./conflict-markers";

/** Style rules of the conflict parts, tinted from the `--term-*` tokens. */
export function conflictThemeRules(): Record<string, Record<string, string>> {
  const tint = (color: string, share: number) =>
    `color-mix(in srgb, var(${color}) ${share}%, transparent)`;
  return {
    ".cm-conflict-current": { backgroundColor: tint("--term-ansi-2", 8) },
    ".cm-conflict-base": { backgroundColor: tint("--term-ansi-3", 8) },
    ".cm-conflict-incoming": { backgroundColor: tint("--term-ansi-4", 8) },
    ".cm-conflict-marker": { color: "var(--term-fg)", fontWeight: "bold" },
    ".cm-conflict-marker-current": { backgroundColor: tint("--term-ansi-2", 10) },
    ".cm-conflict-marker-base": { backgroundColor: tint("--term-ansi-3", 10) },
    ".cm-conflict-marker-incoming": { backgroundColor: tint("--term-ansi-4", 10) },
    ".cm-conflict-active": { outline: "1px solid var(--term-ansi-8)" },
  };
}

function build(doc: EditorView["state"]["doc"], active: number): DecorationSet {
  const builder = new RangeSetBuilder<Decoration>();
  const mark = (line: number, cls: string) =>
    builder.add(doc.line(line).from, doc.line(line).from, Decoration.line({ class: cls }));
  const conflicts = parseConflicts(doc.toString()).filter((c) => c.end <= doc.lines);
  const lines: [number, string][] = [];
  conflicts.forEach((c: Conflict, index) => {
    const extra = index === active ? " cm-conflict-active" : "";
    const part = (from: number, to: number, cls: string) => {
      for (let n = from; n <= to; n++) lines.push([n, cls + extra]);
    };
    lines.push([c.start, `cm-conflict-marker cm-conflict-marker-current${extra}`]);
    part(c.start + 1, (c.base ?? c.separator) - 1, "cm-conflict-current");
    if (c.base !== null) {
      lines.push([c.base, `cm-conflict-marker cm-conflict-marker-base${extra}`]);
      part(c.base + 1, c.separator - 1, "cm-conflict-base");
    }
    lines.push([c.separator, `cm-conflict-marker${extra}`]);
    part(c.separator + 1, c.end - 1, "cm-conflict-incoming");
    lines.push([c.end, `cm-conflict-marker cm-conflict-marker-incoming${extra}`]);
  });
  lines.sort((a, b) => a[0] - b[0]);
  for (const [line, cls] of lines) mark(line, cls);
  return builder.finish();
}

/** Colors the parts of every conflict and labels the marker lines (the active one outlined). */
export function conflictExtension(activeConflict: () => number): Extension {
  return [
    ViewPlugin.fromClass(
      class {
        decorations: DecorationSet;
        shown = activeConflict();
        constructor(view: EditorView) {
          this.decorations = build(view.state.doc, this.shown);
        }
        update(update: { docChanged: boolean; view: EditorView }) {
          const active = activeConflict();
          if (update.docChanged || active !== this.shown) {
            this.shown = active;
            this.decorations = build(update.view.state.doc, active);
          }
        }
      },
      { decorations: (plugin) => plugin.decorations },
    ),
  ];
}
