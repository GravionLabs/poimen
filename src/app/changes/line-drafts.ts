import { ChangeSet, Text } from "@codemirror/state";
import { movedLines, type DraftInput } from "./comment-extension";
import { replacement } from "./replacement";

/** An open line comment box of one file of the diff. */
export interface LineDraft {
  side: "old" | "new";
  start: number;
  end: number;
  selected?: string | null;
  input: DraftInput;
  /** Lines from `start` to where a Shift-click extends from. */
  anchor: number;
  /** The text of the lines `start`..`end` of `doc`, the side as it was when written here. */
  quote: string;
  doc: string;
}

export function quoteLines(doc: Text, start: number, end: number): string {
  return Array.from({ length: end - start + 1 }, (_, i) => doc.line(start + i).text).join("\n");
}

/**
 * Where the lines of `draft` are in `doc`, which may be another read of the file: the place of its
 * quoted text nearest to where the change from `draft.doc` moves it, else that moved place.
 */
export function placeDraft(draft: LineDraft, doc: Text): { start: number; end: number } {
  const next = doc.toString();
  if (next === draft.doc) return { start: draft.start, end: draft.end };
  const changes = ChangeSet.of(replacement(draft.doc, next), draft.doc.length);
  const hint = movedLines(changes, Text.of(draft.doc.split("\n")), doc, draft.start, draft.end);
  const length = draft.end - draft.start + 1;
  let found: number | null = null;
  for (let start = 1; start + length - 1 <= doc.lines; start++) {
    if (quoteLines(doc, start, start + length - 1) !== draft.quote) continue;
    if (found === null || Math.abs(start - hint.start) < Math.abs(found - hint.start))
      found = start;
  }
  if (found !== null) return { start: found, end: found + length - 1 };
  const end = Math.min(hint.end, doc.lines);
  return { start: Math.min(hint.start, end), end };
}
