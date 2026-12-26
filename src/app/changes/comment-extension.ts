import {
  StateEffect,
  StateField,
  type ChangeDesc,
  type EditorState,
  type Extension,
  type Range,
  type Text,
} from "@codemirror/state";
import {
  Decoration,
  EditorView,
  WidgetType,
  lineNumbers,
  type DecorationSet,
} from "@codemirror/view";

/** A saved comment as the editor shows it (one side of the diff). */
export interface DiffComment {
  id: string;
  start: number;
  end: number;
  text: string;
}

/**
 * A review finding or a review thread of the pull request as the editor shows it: read-only, with a
 * button to send it to the agent.
 */
export interface FindingMark {
  id: string;
  start: number;
  end: number;
  severity: "blocking" | "note" | "thread";
  title: string;
  why: string;
  /** Already among the pending comments. */
  added: boolean;
}

/** The range a comment is being written for. */
export interface Draft {
  start: number;
  end: number;
  /** What is typed so far; the owner keeps the object for as long as the draft is open. */
  input: DraftInput;
}

/** The text and the cursor of the draft box, written by the box itself. */
export interface DraftInput {
  text: string;
  from: number;
  to: number;
  /** A box showed it before: a new one takes the focus only when nothing else has it. */
  shown: boolean;
}

export function emptyInput(): DraftInput {
  return { text: "", from: 0, to: 0, shown: false };
}

/** What the editor tells its owner: line number clicks and the draft box buttons. */
export interface CommentHandlers {
  line(line: number, shift: boolean): void;
  save(text: string): void;
  cancel(): void;
  /** "Send to agent" on a finding or a review thread. */
  finding(id: string): void;
}

/** The lines a text selection covers. */
export interface SelectionRange {
  start: number;
  end: number;
  /** The covered lines. */
  quote: string;
  /** The selected text when it is only part of `quote`, else `null`. */
  selected: string | null;
}

/**
 * The line range of the main selection, `null` for a cursor. A selection that ends at the start
 * of a line does not cover that line. A selection inside the lines marks what is selected.
 */
export function selectionRange(state: EditorState): SelectionRange | null {
  const { from, to } = state.selection.main;
  if (from === to) return null;
  const doc = state.doc;
  const first = doc.lineAt(from);
  const last = doc.lineAt(to);
  const lastLine =
    last.number > first.number && to === last.from ? doc.line(last.number - 1) : last;
  const lines = [];
  for (let n = first.number; n <= lastLine.number; n++) lines.push(doc.line(n).text);
  const quote = lines.join("\n");
  const selected = state.sliceDoc(from, to);
  const whole = selected === quote || selected === `${quote}\n`;
  return {
    start: first.number,
    end: lastLine.number,
    quote,
    selected: whole ? null : selected.replace(/\n$/, ""),
  };
}

/** What the editor tells its owner about a selection: its menu and its shortcut. */
export interface SelectionHandlers {
  /** A context menu on a selection, at the pointer. */
  menu(at: { x: number; y: number }, selection: SelectionRange): void;
  /** A key down in the editor; `selection` is `null` without one. Return `true` when handled. */
  key(event: KeyboardEvent, selection: SelectionRange | null): boolean;
}

/** Reports a context menu on a selection (the browser's menu stays without one) and key downs. */
export function selectionExtension(handlers: SelectionHandlers): Extension {
  return EditorView.domEventHandlers({
    contextmenu(event, view) {
      const selection = selectionRange(view.state);
      if (!selection) return false;
      event.preventDefault();
      handlers.menu({ x: event.clientX, y: event.clientY }, selection);
      return true;
    },
    keydown(event, view) {
      return handlers.key(event, selectionRange(view.state));
    },
  });
}

/** Where the lines `start`..`end` of `before` are in `after`, once `changes` are applied. */
export function movedLines(
  changes: ChangeDesc,
  before: Text,
  after: Text,
  start: number,
  end: number,
): { start: number; end: number } {
  if (start < 1 || end < start || end > before.lines) return { start, end };
  const from = after.lineAt(changes.mapPos(before.line(start).from, 1)).number;
  const to = after.lineAt(changes.mapPos(before.line(end).to, -1)).number;
  return { start: from, end: Math.max(from, to) };
}

export const setComments = StateEffect.define<readonly DiffComment[]>();
export const setDraft = StateEffect.define<Draft | null>();
export const setFindings = StateEffect.define<readonly FindingMark[]>();

class FindingBox extends WidgetType {
  constructor(
    private readonly mark: FindingMark,
    private readonly handlers: CommentHandlers,
  ) {
    super();
  }
  override eq(other: FindingBox): boolean {
    const a = this.mark;
    const b = other.mark;
    return (
      a.id === b.id &&
      a.start === b.start &&
      a.end === b.end &&
      a.severity === b.severity &&
      a.title === b.title &&
      a.why === b.why &&
      a.added === b.added
    );
  }
  override toDOM(): HTMLElement {
    const m = this.mark;
    const box = document.createElement("div");
    box.className = `cm-comment-box cm-finding-box cm-finding-${m.severity}`;
    const head = document.createElement("div");
    head.className = "cm-comment-range";
    const lines = m.start === m.end ? `Line ${m.start}` : `Lines ${m.start}-${m.end}`;
    const kind = m.severity === "thread" ? "review thread" : m.severity;
    head.textContent = `${kind} · ${lines}`;
    const title = document.createElement("div");
    title.className = "cm-finding-title";
    title.textContent = m.title;
    const why = document.createElement("div");
    why.className = "cm-comment-text";
    why.textContent = m.why;
    const send = document.createElement("button");
    send.type = "button";
    send.className = "cm-finding-send";
    send.textContent = m.added ? "Added to comments" : "Send to agent";
    send.disabled = m.added;
    send.addEventListener("click", () => this.handlers.finding(m.id));
    const actions = document.createElement("div");
    actions.className = "cm-comment-actions";
    actions.append(send);
    box.append(head, title, why, actions);
    return box;
  }
  override ignoreEvent(): boolean {
    return true;
  }
}

class CommentBox extends WidgetType {
  constructor(private readonly comment: DiffComment) {
    super();
  }
  override eq(other: CommentBox): boolean {
    const a = this.comment;
    const b = other.comment;
    return a.id === b.id && a.text === b.text && a.start === b.start && a.end === b.end;
  }
  override toDOM(): HTMLElement {
    const box = document.createElement("div");
    box.className = "cm-comment-box";
    const range = document.createElement("div");
    range.className = "cm-comment-range";
    range.textContent =
      this.comment.start === this.comment.end
        ? `Line ${this.comment.start}`
        : `Lines ${this.comment.start}-${this.comment.end}`;
    const text = document.createElement("div");
    text.className = "cm-comment-text";
    text.textContent = this.comment.text;
    box.append(range, text);
    return box;
  }
  override ignoreEvent(): boolean {
    return false;
  }
}

class DraftBox extends WidgetType {
  constructor(
    private readonly draft: Draft,
    private readonly handlers: CommentHandlers,
  ) {
    super();
  }
  override eq(other: DraftBox): boolean {
    const a = this.draft;
    const b = other.draft;
    return a.input === b.input && a.start === b.start && a.end === b.end;
  }
  /** The lines of the same draft moved: the box stays, with its focus and undo history. */
  override updateDOM(dom: HTMLElement, _view: EditorView, from: DraftBox): boolean {
    const input = dom.querySelector("textarea");
    if (!input || from.draft.input !== this.draft.input) return false;
    this.label(input);
    return true;
  }
  private label(input: HTMLTextAreaElement): void {
    const { start, end } = this.draft;
    input.placeholder =
      start === end ? `Comment on line ${start}` : `Comment on lines ${start}-${end}`;
    input.setAttribute("aria-label", input.placeholder);
  }
  override toDOM(): HTMLElement {
    const box = document.createElement("div");
    box.className = "cm-comment-box cm-comment-draft";
    const input = document.createElement("textarea");
    input.className = "cm-comment-input";
    input.rows = 3;
    this.label(input);
    const typed = this.draft.input;
    input.value = typed.text;
    input.setSelectionRange(typed.from, typed.to);
    const keep = () => {
      typed.text = input.value;
      typed.from = input.selectionStart;
      typed.to = input.selectionEnd;
    };
    for (const type of ["input", "keyup", "mouseup", "select", "blur"]) {
      input.addEventListener(type, keep);
    }
    const save = document.createElement("button");
    save.type = "button";
    save.className = "cm-comment-save";
    save.textContent = "Add comment";
    const cancel = document.createElement("button");
    cancel.type = "button";
    cancel.className = "cm-comment-cancel";
    cancel.textContent = "Cancel";
    save.addEventListener("click", () => this.handlers.save(input.value));
    cancel.addEventListener("click", () => this.handlers.cancel());
    input.addEventListener("keydown", (event) => {
      if (event.key === "Escape") this.handlers.cancel();
      else if (event.key === "Enter" && (event.ctrlKey || event.metaKey))
        this.handlers.save(input.value);
      else return;
      event.preventDefault();
    });
    const actions = document.createElement("div");
    actions.className = "cm-comment-actions";
    actions.append(save, cancel);
    box.append(input, actions);
    const restored = typed.shown;
    typed.shown = true;
    queueMicrotask(() => {
      // A box built again must not take the keyboard from where the user went meanwhile.
      const active = document.activeElement;
      if (!restored || !active || active === document.body) input.focus();
    });
    return box;
  }
  override ignoreEvent(): boolean {
    return true;
  }
}

interface Shown {
  comments: readonly DiffComment[];
  draft: Draft | null;
  findings: readonly FindingMark[];
  decorations: DecorationSet;
}

function decorate(
  view: { doc: EditorView["state"]["doc"] },
  comments: readonly DiffComment[],
  draft: Draft | null,
  findings: readonly FindingMark[],
  handlers: CommentHandlers,
): DecorationSet {
  const doc = view.doc;
  const ranges: Range<Decoration>[] = [];
  const mark = (start: number, end: number, widget: WidgetType, cls = "cm-commented-line") => {
    if (start < 1 || end < start || end > doc.lines) return;
    for (let n = start; n <= end; n++) {
      ranges.push(Decoration.line({ class: cls }).range(doc.line(n).from));
    }
    ranges.push(Decoration.widget({ widget, block: true, side: 1 }).range(doc.line(end).to));
  };
  for (const c of comments) mark(c.start, c.end, new CommentBox(c));
  for (const f of findings) {
    mark(
      f.start,
      f.end,
      new FindingBox(f, handlers),
      `cm-finding-line cm-finding-line-${f.severity}`,
    );
  }
  if (draft) mark(draft.start, draft.end, new DraftBox(draft, handlers));
  return Decoration.set(ranges, true);
}

/**
 * Line comments on a CodeMirror editor: a line number click (with Shift, a range) reports through
 * `handlers.line`, saved comments and the draft box are block widgets below their last line.
 * Fed with the {@link setComments} and {@link setDraft} effects.
 */
export function commentExtension(handlers: CommentHandlers): Extension {
  const field = StateField.define<Shown>({
    create: () => ({
      comments: [],
      draft: null,
      findings: [],
      decorations: Decoration.none,
    }),
    update(value, tr) {
      let { comments, draft, findings } = value;
      let changed = false;
      for (const effect of tr.effects) {
        if (effect.is(setComments)) {
          comments = effect.value;
          changed = true;
        } else if (effect.is(setFindings)) {
          findings = effect.value;
          changed = true;
        } else if (effect.is(setDraft)) {
          draft = effect.value;
          changed = true;
        }
      }
      if (!changed && tr.docChanged) {
        // Lines move with an edit: comments, findings and the draft follow their text.
        const moved = (start: number, end: number) =>
          movedLines(tr.changes, tr.startState.doc, tr.state.doc, start, end);
        comments = comments.map((c) => ({ ...c, ...moved(c.start, c.end) }));
        findings = findings.map((f) => ({ ...f, ...moved(f.start, f.end) }));
        if (draft) draft = { ...draft, ...moved(draft.start, draft.end) };
        changed = true;
      }
      if (!changed) return value;
      return {
        comments,
        draft,
        findings,
        decorations: decorate(tr.state, comments, draft, findings, handlers),
      };
    },
    provide: (f) => EditorView.decorations.from(f, (v) => v.decorations),
  });
  return [
    field,
    lineNumbers({
      domEventHandlers: {
        mousedown(view, block, event) {
          if ((event as MouseEvent).button !== 0) return false;
          handlers.line(view.state.doc.lineAt(block.from).number, (event as MouseEvent).shiftKey);
          return true;
        },
      },
    }),
    EditorView.baseTheme({
      ".cm-lineNumbers .cm-gutterElement": { cursor: "pointer" },
      ".cm-commented-line": {
        backgroundColor: "color-mix(in srgb, var(--term-ansi-4) 14%, transparent)",
      },
      ".cm-finding-line-blocking": {
        backgroundColor: "color-mix(in srgb, var(--term-ansi-1) 14%, transparent)",
      },
      ".cm-finding-line-note": {
        backgroundColor: "color-mix(in srgb, var(--term-ansi-3) 14%, transparent)",
      },
      ".cm-finding-line-thread": {
        backgroundColor: "color-mix(in srgb, var(--term-ansi-5) 14%, transparent)",
      },
      ".cm-finding-thread": { borderColor: "var(--term-ansi-5)" },
      ".cm-finding-blocking": { borderColor: "var(--term-ansi-1)" },
      ".cm-finding-note": { borderColor: "var(--term-ansi-3)" },
      ".cm-finding-title": { fontWeight: "600" },
      ".cm-finding-send:disabled": { opacity: "0.6", cursor: "default" },
      ".cm-comment-box": {
        margin: "var(--h-space-1) var(--h-space-2) var(--h-space-1) calc(var(--h-space-1) * 12)",
        padding: "calc(var(--h-space-1) * 1.5) var(--h-space-2)",
        border: "1px solid var(--term-ansi-4)",
        borderRadius: "4px",
        backgroundColor: "var(--term-bg)",
        color: "var(--term-fg)",
        fontFamily: "inherit",
      },
      ".cm-comment-range": {
        color: "var(--term-ansi-8)",
        fontSize: "var(--h-font-size-xs)",
      },
      ".cm-comment-text": { whiteSpace: "pre-wrap" },
      ".cm-comment-input": {
        display: "block",
        width: "100%",
        boxSizing: "border-box",
        font: "inherit",
        color: "inherit",
        background: "transparent",
        border: "1px solid var(--term-ansi-8)",
        resize: "vertical",
      },
      ".cm-comment-actions": {
        display: "flex",
        gap: "calc(var(--h-space-1) * 1.5)",
        marginTop: "calc(var(--h-space-1) * 1.5)",
      },
      ".cm-comment-actions button": {
        font: "inherit",
        color: "inherit",
        background: "transparent",
        border: "1px solid var(--h-content-border-color, var(--term-ansi-8))",
        borderRadius: "var(--h-border-radius-sm)",
        minHeight: "var(--control-height)",
        padding: "0 calc(var(--h-space-1) * 2.5)",
        cursor: "pointer",
      },
      ".cm-comment-actions button:focus-visible": {
        outline: "2px solid var(--app-action-text)",
        outlineOffset: "1px",
      },
      ".cm-comment-actions button.cm-comment-save, .cm-comment-actions button.cm-finding-send": {
        background: "var(--app-action)",
        borderColor: "var(--app-action)",
        color: "var(--h-primary-contrast-color)",
      },
      ".cm-comment-actions button:disabled": {
        opacity: "0.6",
        cursor: "default",
      },
    }),
  ];
}
