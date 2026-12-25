import { EditorView } from "@codemirror/view";

/**
 * Puts the cursor at the start of `line` (1-based, clamped to the document) and scrolls it to the
 * top of the view.
 */
export function revealLines(view: EditorView | null, line: number): void {
  if (!view) return;
  const anchor = view.state.doc.line(Math.min(Math.max(line, 1), view.state.doc.lines)).from;
  view.dispatch({
    selection: { anchor },
    effects: EditorView.scrollIntoView(anchor, { y: "start", yMargin: 8 }),
  });
}
