/** One conflict block of a file, as 1-based line numbers (`end` is the `>>>>>>>` line). */
export interface Conflict {
  /** The `<<<<<<<` line. */
  start: number;
  /** The `|||||||` line of a diff3 conflict. */
  base: number | null;
  /** The `=======` line. */
  separator: number;
  /** The `>>>>>>>` line. */
  end: number;
  /** Text after `<<<<<<<` (usually `HEAD`). */
  currentLabel: string;
  /** Text after `|||||||`, `null` without a base part. */
  baseLabel: string | null;
  /** Text after `>>>>>>>`. */
  incomingLabel: string;
}

const MARK = /^(<{7}|\|{7}|={7}|>{7})(?: (.*))?$/;

/**
 * Finds the conflict blocks of `text`: `<<<<<<<`, optional `|||||||`, `=======`, `>>>>>>>`, each
 * marker at the start of a line. Git does not nest blocks, so a `<<<<<<<` inside an open block
 * starts the block again; a block that never closes, or has no `=======`, is left out.
 */
export function parseConflicts(text: string): Conflict[] {
  const found: Conflict[] = [];
  let open: {
    start: number;
    currentLabel: string;
    base: number | null;
    baseLabel: string | null;
    separator: number | null;
  } | null = null;
  const lines = text.split("\n");
  for (let i = 0; i < lines.length; i++) {
    const match = MARK.exec(lines[i]!.replace(/\r$/, ""));
    if (!match) continue;
    const kind = match[1]![0];
    const label = (match[2] ?? "").trim();
    const line = i + 1;
    if (kind === "<") {
      open = { start: line, currentLabel: label, base: null, baseLabel: null, separator: null };
    } else if (!open) {
      continue;
    } else if (kind === "|") {
      if (open.base === null && open.separator === null) {
        open.base = line;
        open.baseLabel = label;
      } else open = null;
    } else if (kind === "=") {
      if (label === "" && open.separator === null) open.separator = line;
      else if (label !== "") continue;
      else open = null;
    } else if (open.separator !== null) {
      found.push({
        start: open.start,
        base: open.base,
        separator: open.separator,
        end: line,
        currentLabel: open.currentLabel,
        baseLabel: open.baseLabel,
        incomingLabel: label,
      });
      open = null;
    }
  }
  return found;
}
