import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  ElementRef,
  effect,
  inject,
  EventEmitter,
  Input,
  Output,
  computed,
  signal,
  untracked,
} from "@angular/core";
import { HxTheme } from "@gravionlabs/helix-ui";
import { MergeView, goToNextChunk, goToPreviousChunk, unifiedMergeView } from "@codemirror/merge";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import {
  Annotation,
  ChangeSet,
  Compartment,
  EditorState,
  Text,
  type Extension,
} from "@codemirror/state";
import { EditorView, keymap, lineNumbers, type ViewUpdate } from "@codemirror/view";
import { HxButton } from "@gravionlabs/helix-ui";
import { diffHighlight, loadLanguage } from "./diff-language";
import type { DiffJump, DiffLayout } from "./changes";
import { EditorDocuments, isDirty } from "../core/editor-documents";
import { changesTab } from "../core/editor-tabs";
import { findExtension } from "../file-preview/find-extension";
import { Keymap } from "../core/keymap";
import { SpaceActions } from "../core/space-actions";
import { ConflictBar } from "../file-preview/conflict-bar";
import { DocumentSession } from "../file-preview/document-session";
import { WriterBar } from "../file-preview/writer-bar";
import { LineMenu, lineMenuExtension } from "../file-preview/line-menu";
import { RemoteSources } from "../file-preview/remote-url";
import { ContextMenu } from "../ui/context-menu/context-menu";
import { plainGroups } from "../ui/context-menu/menu-model";
import {
  commentExtension,
  emptyInput,
  movedLines,
  selectionExtension,
  setComments,
  setDraft,
  setFindings,
  type DiffComment,
  type FindingMark,
  type Draft,
  type DraftInput,
  type SelectionHandlers,
  type SelectionRange,
} from "./comment-extension";
import { ChangesDrafts } from "./changes-drafts";
import type { NewComment } from "./line-comments";
import { placeDraft, quoteLines } from "./line-drafts";
import { replacement } from "./replacement";
import { revealLines } from "./reveal-lines";

/** The changes that turn `from` into `to`. */
function changesBetween(from: string, to: string): ChangeSet {
  return ChangeSet.of(from === to ? [] : replacement(from, to), from.length);
}

/** Marks a change the editor makes to follow the buffer: it is no edit of the user. */
const followed = Annotation.define<boolean>();

type Side = "old" | "new";

/** A pending comment of the open file, as handed to the editor. */
export interface FileComment extends DiffComment {
  side: Side;
}

/** New stored lines of the comment `id`. */
export interface CommentMove {
  id: string;
  start: number;
  end: number;
}

/** The changes from `from`, the text stored lines refer to, to the text the new side shows. */
interface Track {
  from: string;
  changes: ChangeSet;
}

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

/**
 * A diff of `old` against `new` with CodeMirror's merge view: inline (one pane with the removed
 * lines in between) or side by side. The only place that imports CodeMirror. Read-only, except the
 * new side of a working tree file given as `editPath` (#1338): its text is the shared buffer of
 * `EditorDocuments`, so the diff and a preview tab of the file show one text with one dirty mark.
 */
@Component({
  selector: "app-diff-editor",
  imports: [ContextMenu, ConflictBar, WriterBar, HxButton],
  templateUrl: "./diff-editor.html",
  styles: `
    :host {
      display: flex;
      flex-direction: column;
      min-height: 0;
      min-width: 0;
      overflow: hidden;
    }
    :host ::ng-deep > .cm-mergeView,
    :host ::ng-deep > .cm-editor {
      flex: 1 1 0;
      min-height: 0;
    }
    :host ::ng-deep .cm-mergeView {
      height: 100%;
    }
    .edit-bar {
      display: flex;
      align-items: center;
      gap: var(--h-space-2);
      padding: var(--h-space-1) var(--h-space-2);
      border-bottom: 1px solid var(--h-content-border-color);
      font-size: var(--h-font-size-xs);
    }
    :host ::ng-deep .cm-mergeViewEditors {
      height: 100%;
    }
    :host ::ng-deep .cm-mergeViewEditor {
      flex: 1;
      min-width: 0;
    }
    :host ::ng-deep .cm-mergeViewEditor > .cm-editor {
      height: 100%;
    }
    :host ::ng-deep .cm-mergeView .cm-scroller {
      overflow: auto;
    }
    :host ::ng-deep .cm-merge-gutter {
      width: 4px;
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class DiffEditor {
  // Decorator inputs (set into signals): the specs run without Angular's compiler transform.
  private readonly oldText = signal("");
  private readonly newText = signal("");
  private readonly filePath = signal("");
  private readonly mode = signal<DiffLayout>("split");
  @Input({ required: true }) set old(value: string) {
    this.oldText.set(value);
  }
  @Input({ required: true }) set new(value: string) {
    this.newText.set(value);
  }
  @Input() set path(value: string) {
    this.filePath.set(value);
  }
  @Input() set layout(value: DiffLayout) {
    this.mode.set(value);
  }
  protected readonly editing = signal<string | null>(null);
  /**
   * The absolute path of the working tree file whose new side is editable; `null`: read-only (a
   * deleted, binary or large file, the compare view). The caller decides, the editor trusts it.
   */
  @Input() set editPath(value: string | null) {
    this.editing.set(value);
  }
  private readonly repo = signal<string | null>(null);
  /** The git directory `path` is relative to, for "Copy remote URL" and "Copy relative path". */
  @Input() set repoDir(value: string | null) {
    this.repo.set(value);
  }
  /** `false`: line numbers without the comments of a review (the compare view of a file). */
  @Input() commentable = true;
  private readonly shown = signal<readonly FileComment[]>([]);
  /** The pending comments of the open file; they show as boxes below their lines. */
  @Input() set comments(value: readonly FileComment[] | null) {
    this.shown.set(value ?? []);
  }
  private readonly marks = signal<readonly FindingMark[]>([]);
  /** The review findings of the open file (new side), shown read-only at their lines. */
  @Input() set findings(value: readonly FindingMark[] | null) {
    this.marks.set(value ?? []);
  }
  /** "Send to agent" on a finding: its id and the code at its lines. */
  @Output() readonly findingSent = new EventEmitter<{
    id: string;
    quote: string;
  }>();
  /**
   * Called with a click on a line number of the new side, for "Open in editor" (#1002). A callback,
   * not an output: an output marks the parent dirty and the next check rebuilds the draft box.
   */
  @Input() onLineChosen: ((chosen: { path: string; line: number }) => void) | null = null;
  /**
   * The stored lines of comments of the new side moved: the file was read again after an edit was
   * saved (or changed on disk), so the lines they refer to are elsewhere in it now.
   */
  @Output() readonly commentsMoved = new EventEmitter<CommentMove[]>();
  /** A comment written in the draft box. */
  @Output() readonly commentAdded = new EventEmitter<NewComment>();
  /** "Send to agent" on a selection (menu or shortcut): the comment, its note empty. */
  @Output() readonly selectionSent = new EventEmitter<NewComment>();
  @Input() set jump(request: DiffJump | null) {
    if (request?.step === "next") this.next();
    else if (request?.step === "previous") this.previous();
  }

  private revealed: { line: number } | null = null;
  /** The last read and the editable file it was seen with; `awaited`: that file's is to come. */
  private lastRead: { path: string | null; text: string } | null = null;
  private awaited = false;
  /** A line of the new side to scroll to; each request is a new object. */
  @Input() set reveal(request: { line: number } | null) {
    this.revealed = request;
    if (request) revealLines(this.active(), request.line);
  }

  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);
  private readonly hxTheme = inject(HxTheme);
  private readonly documents = inject(EditorDocuments);
  private readonly viewId = computed(() => changesTab(this.repo() ?? ""));
  protected readonly session = new DocumentSession(
    this.documents,
    computed(() => this.editing() ?? ""),
    this.viewId,
  );
  /** The new side takes input: the buffer is text and no other view writes it. */
  private readonly writable = computed(
    () => this.editing() !== null && this.session.text() !== null && !this.session.elsewhere(),
  );
  /** The text of the new side: the shared buffer when editing, else what the caller read. */
  private readonly target = computed(() =>
    this.editing() !== null ? (this.session.text() ?? this.newText()) : this.newText(),
  );
  private readonly access = new Compartment();
  private readonly keymap = inject(Keymap);
  private readonly drafts = inject(ChangesDrafts);
  protected readonly lineMenu = new LineMenu(
    () => {
      const dir = this.repo()?.replace(/\/+$/, "") ?? null;
      const relative = this.filePath();
      return { dir, path: dir ? `${dir}/${relative}` : relative, relative };
    },
    () => this.sideView("new")?.state ?? null,
    inject(RemoteSources),
    inject(SpaceActions),
  );
  protected readonly menuAt = signal<{ x: number; y: number } | null>(null);
  protected readonly menuGroups = computed(() =>
    plainGroups([
      { id: "add", label: "Add as comment", testId: "selection-add" },
      {
        id: "send",
        label: "Send to agent",
        shortcut: this.keymap.label("sendSelectionToAgent"),
        testId: "selection-send",
      },
    ]),
  );
  private picked: (SelectionRange & { side: Side }) | null = null;
  private view: EditorView | null = null;
  private merge: MergeView | null = null;
  private generation = 0;
  private draft: (Draft & { side: Side; selected?: string | null }) | null = null;
  private anchor: { side: Side; line: number } | null = null;

  constructor() {
    effect(() => {
      const old = this.oldText();
      const editable = this.editing() !== null;
      // An editable side follows the buffer in place (below): a rebuild would drop cursor and undo.
      const next = editable ? untracked(this.target) : this.newText();
      const layout = this.mode();
      const dark = this.hxTheme.dark();
      const path = this.filePath();
      // Comments and findings have their own effects: they never rebuild the editor.
      untracked(() => this.build(old, next, layout, dark, path, editable));
    });
    effect(() => {
      const text = this.target();
      untracked(() => this.follow(text));
    });
    effect(() => {
      const writable = this.writable();
      untracked(() => {
        const effects = this.access.reconfigure(EditorState.readOnly.of(!writable));
        this.sideView("new")?.dispatch({ effects });
      });
    });
    // The file as the caller read it: the buffer rests on it, or asks when it changed meanwhile.
    effect((onCleanup) => {
      const path = this.editing();
      const text = this.newText();
      untracked(() => {
        this.rebase();
        this.pushComments();
        this.pushFindings();
        this.revealArrived(path, text);
      });
      if (path === null) return;
      untracked(() => {
        this.documents.hold(this.viewId(), path);
        void this.session.read();
      });
      const view = this.viewId();
      onCleanup(() => {
        const doc = this.documents.document(path);
        // A dirty buffer stays held: closing the Changes tab asks about it.
        if (doc && isDirty(doc)) return;
        this.documents.release(path, view);
        this.documents.unhold(view, path);
      });
    });
    // The diff writes the buffer only while its edit is unsaved: a clean buffer has no writer, so a
    // preview tab or pane editor of the file can edit it again (the diff claims it on its next edit).
    effect(() => {
      const doc = this.session.doc();
      if (doc && doc.writer === this.viewId() && !isDirty(doc)) {
        untracked(() => this.session.release());
      }
    });
    effect(() => {
      this.shown();
      this.pushComments();
    });
    effect(() => {
      this.marks();
      this.pushFindings();
    });
    inject(DestroyRef).onDestroy(() => this.dispose());
  }

  /** Scrolls to the next changed chunk and puts the cursor there. */
  next(): void {
    const view = this.active();
    if (view) goToNextChunk(view);
  }

  /** Scrolls to the previous changed chunk. */
  previous(): void {
    const view = this.active();
    if (view) goToPreviousChunk(view);
  }

  /** Gives the diff the keyboard focus. */
  focus(): void {
    this.active()?.focus();
  }

  /**
   * A click on a line number: starts a comment on the line; with Shift on the same side it
   * extends the range from where the comment was started.
   */
  lineClicked(side: Side, line: number, shift: boolean): void {
    if (side === "new") this.onLineChosen?.({ path: this.filePath(), line });
    const anchor = this.anchor;
    if (shift && anchor && anchor.side === side && this.draft?.side === side) {
      // The extended range is the same draft: what is typed stays.
      const range = { start: Math.min(anchor.line, line), end: Math.max(anchor.line, line) };
      this.openDraft({ side, ...range, input: this.draft.input });
    } else {
      this.anchor = { side, line };
      this.openDraft({ side, start: line, end: line, input: this.inputFor(side, line, line) });
    }
  }

  protected pickMenu(id: string): void {
    this.menuAt.set(null);
    const selection = this.picked;
    this.picked = null;
    if (!selection) return;
    if (id === "add") this.addSelection(selection);
    else if (id === "send") this.sendSelection(selection);
  }

  /** "Add as comment": the draft box for the selected lines. */
  private addSelection(selection: SelectionRange & { side: Side }): void {
    const { side, start, end, selected } = selection;
    this.anchor = { side, line: start };
    this.openDraft({ side, start, end, selected, input: this.inputFor(side, start, end) });
  }

  /** The typed text of the open draft when it is for these lines, else an empty one. */
  private inputFor(side: Side, start: number, end: number): DraftInput {
    const open = this.draft;
    const same = open?.side === side && open.start === start && open.end === end;
    return same ? open.input : emptyInput();
  }

  private openDraft(draft: Draft & { side: Side; selected?: string | null }): void {
    this.draft = draft;
    this.keepDraft();
    this.pushDraft();
  }

  /** Writes the draft, with the text its lines have now, to where it outlives this editor. */
  private keepDraft(): void {
    const draft = this.draft;
    const doc = draft && this.sideView(draft.side)?.state.doc;
    if (!draft || !doc) return;
    this.lineDrafts().set(this.filePath(), {
      ...draft,
      anchor: (this.anchor?.line ?? draft.start) - draft.start,
      quote: quoteLines(doc, draft.start, draft.end),
      doc: doc.toString(),
    });
  }

  /** Shows the kept draft of the file where its lines are in the text shown now. */
  private restoreDraft(): void {
    const kept = this.commentable ? this.lineDrafts().get(this.filePath()) : undefined;
    const doc = kept && this.sideView(kept.side)?.state.doc;
    this.draft = null;
    this.anchor = null;
    if (kept && doc) {
      const { side, selected, input } = kept;
      const lines = placeDraft(kept, doc);
      this.draft = { side, selected, input, ...lines };
      this.anchor = { side, line: lines.start + kept.anchor };
    }
    this.pushDraft();
  }

  private lineDrafts() {
    return this.drafts.for(this.repo() ?? "").lines;
  }

  /** "Send to agent": the selected lines as a comment without a note, sent at once. */
  private sendSelection(selection: SelectionRange & { side: Side }): void {
    const lines =
      selection.side === "new" ? this.toStored(selection.start, selection.end) : selection;
    this.selectionSent.emit({
      path: this.filePath(),
      side: selection.side,
      start: lines.start,
      end: lines.end,
      quote: selection.quote,
      ...(selection.selected ? { selected: selection.selected } : {}),
      text: "",
    });
  }

  private selectionHandlers(side: Side): SelectionHandlers {
    return {
      menu: (at, selection) => {
        this.picked = { ...selection, side };
        this.menuAt.set(at);
      },
      key: (event, selection) => {
        if (!selection || !this.keymap.is("sendSelectionToAgent", event)) return false;
        event.preventDefault();
        this.sendSelection({ ...selection, side });
        return true;
      },
    };
  }

  private saveDraft(text: string): void {
    const draft = this.draft;
    const view = draft && this.sideView(draft.side);
    const value = text.trim();
    if (!draft || !view || !value) return;
    const quote = quoteLines(view.state.doc, draft.start, draft.end);
    this.cancelDraft();
    const lines = draft.side === "new" ? this.toStored(draft.start, draft.end) : draft;
    this.commentAdded.emit({
      path: this.filePath(),
      side: draft.side,
      start: lines.start,
      end: lines.end,
      quote,
      ...(draft.selected ? { selected: draft.selected } : {}),
      text: value,
    });
  }

  private cancelDraft(): void {
    this.lineDrafts().delete(this.filePath());
    this.draft = null;
    this.anchor = null;
    this.pushDraft();
  }

  private sideView(side: Side): EditorView | null {
    return side === "old" ? (this.merge?.a ?? null) : (this.merge?.b ?? this.view);
  }

  /**
   * The edits since `newText`, the text the stored lines of comments refer to (the file as last
   * read); `null` while the new side is not editable.
   */
  private edits: Track | null = null;
  /**
   * The edits since the first read of the file in this editor, the text the lines of findings refer
   * to: a finding file is not rewritten, so its lines follow every edit and every new read.
   */
  private carried: Track | null = null;
  /** The file `edits` and `carried` belong to. */
  private tracked: string | null = null;

  /**
   * Counts the edits from `newText` again: what the new side shows beyond it is an edit. When the
   * same file was read again (after a save, or changed on disk), the stored comment lines move to
   * where their lines are in the new read.
   */
  private rebase(): void {
    const path = this.editing();
    const doc = path === null ? undefined : this.sideView("new")?.state.doc.toString();
    if (path === null || doc === undefined) {
      this.edits = this.carried = null;
      this.tracked = null;
      return;
    }
    const base = this.newText();
    const same = this.tracked === path;
    const previous = same ? this.edits : null;
    if (previous && previous.from !== base) this.moveComments(previous, doc, base);
    this.edits = { from: base, changes: changesBetween(base, doc) };
    if (!same || this.carried?.changes.newLength !== doc.length) this.carried = { ...this.edits };
    this.tracked = path;
  }

  /** Writes the comment lines of `previous.from` as lines of `base`, through the shown `doc`. */
  private moveComments(previous: Track, doc: string, base: string): void {
    const mapping = previous.changes.compose(changesBetween(doc, base));
    const before = Text.of(previous.from.split("\n"));
    const after = Text.of(base.split("\n"));
    const moves: CommentMove[] = [];
    for (const comment of this.shown()) {
      if (comment.side !== "new") continue;
      const lines = movedLines(mapping, before, after, comment.start, comment.end);
      if (lines.start !== comment.start || lines.end !== comment.end) {
        moves.push({ id: comment.id, ...lines });
      }
    }
    if (moves.length === 0) return;
    // Shown at once; the stored comments come back through `comments` with the same lines.
    const moved = new Map(moves.map((m) => [m.id, m]));
    this.shown.update((all) => all.map((c) => ({ ...c, ...(moved.get(c.id) ?? {}) })));
    this.commentsMoved.emit(moves);
  }

  /** Lines of `track.from` moved to where they are in the edited new side. */
  private toShown<T extends { start: number; end: number }>(item: T, track = this.edits): T {
    const doc = this.sideView("new")?.state.doc;
    if (!track || !doc) return item;
    return {
      ...item,
      ...movedLines(track.changes, Text.of(track.from.split("\n")), doc, item.start, item.end),
    };
  }

  /** Lines of the edited new side moved back to the stored text, for a comment to save. */
  private toStored(start: number, end: number): { start: number; end: number } {
    const edits = this.edits;
    const doc = this.sideView("new")?.state.doc;
    if (!edits || !doc) return { start, end };
    return movedLines(
      edits.changes.desc.invertedDesc,
      doc,
      Text.of(edits.from.split("\n")),
      start,
      end,
    );
  }

  private pushComments(): void {
    for (const side of ["old", "new"] as const) {
      const all = this.shown().filter((c) => c.side === side);
      const list = side === "new" ? all.map((c) => this.toShown(c)) : all;
      this.sideView(side)?.dispatch({ effects: setComments.of(list) });
    }
  }

  private pushFindings(): void {
    this.sideView("new")?.dispatch({
      effects: setFindings.of(this.marks().map((m) => this.toShown(m, this.carried))),
    });
  }

  private sendFinding(id: string): void {
    const stored = this.marks().find((m) => m.id === id);
    const mark = stored && this.toShown(stored, this.carried);
    const doc = this.sideView("new")?.state.doc;
    if (!mark) return;
    const quote =
      doc && mark.start >= 1 && mark.end <= doc.lines
        ? Array.from(
            { length: mark.end - mark.start + 1 },
            (_, i) => doc.line(mark.start + i).text,
          ).join("\n")
        : "";
    this.findingSent.emit({ id, quote });
  }

  private pushDraft(): void {
    for (const side of ["old", "new"] as const) {
      const draft = this.draft?.side === side ? this.draft : null;
      this.sideView(side)?.dispatch({ effects: setDraft.of(draft) });
    }
  }

  /** The view the chunk commands act on: the editor of the new content. */
  private active(): EditorView | null {
    return this.merge?.b ?? this.view;
  }

  /**
   * An editable side takes new content without a rebuild: the request goes to the first content of
   * an opened file. A later read of that file leaves the cursor and the scroll.
   */
  private revealArrived(path: string | null, text: string): void {
    const last = this.lastRead;
    this.lastRead = { path, text };
    // Right after another file is opened the text is still the one of the file before.
    this.awaited ||= last?.path !== path;
    if (!this.awaited || last?.text === text) return;
    this.awaited = false;
    if (this.revealed) revealLines(this.active(), this.revealed.line);
  }

  /** The buffer changed (a preview tab, a reload): the new side takes the difference. */
  private follow(text: string): void {
    const view = this.sideView("new");
    if (!view || this.editing() === null) return;
    const shown = view.state.doc.toString();
    if (shown === text) return;
    view.dispatch({
      changes: replacement(shown, text),
      annotations: followed.of(true),
    });
    this.restoreDraft();
  }

  /** An edit of the user in the new side goes to the shared buffer. */
  private edited(update: ViewUpdate): void {
    if (update.docChanged) {
      for (const track of [this.edits, this.carried]) {
        if (track) track.changes = track.changes.compose(update.changes);
      }
    }
    if (!update.docChanged || update.transactions.some((t) => t.annotation(followed))) return;
    this.moveDraft(update);
    const writer = this.session.doc()?.writer ?? null;
    if (writer === null) this.session.claim();
    this.session.edit({
      text: update.state.doc.toString(),
      history: this.session.history(),
    });
  }

  /** An edit of the user moves the lines of the draft. */
  private moveDraft(update: ViewUpdate): void {
    const draft = this.draft;
    if (draft?.side !== "new") return;
    const { changes, startState, state } = update;
    const lines = movedLines(changes, startState.doc, state.doc, draft.start, draft.end);
    if (this.anchor) this.anchor.line += lines.start - draft.start;
    this.draft = { ...draft, ...lines };
    this.keepDraft();
  }

  protected save(): void {
    this.session.save();
  }

  private build(
    old: string,
    next: string,
    layout: DiffLayout,
    dark: boolean,
    path: string,
    editable: boolean,
  ): void {
    this.dispose();
    const language = new Compartment();
    const comments = (side: Side): Extension =>
      commentExtension({
        line: (line, shift) => this.lineClicked(side, line, shift),
        save: (text) => this.saveDraft(text),
        cancel: () => this.cancelDraft(),
        finding: (id) => this.sendFinding(id),
      });
    const common: Extension[] = [
      language.of([]),
      diffHighlight(),
      EditorView.theme(diffThemeRules(), { dark }),
      EditorView.lineWrapping,
      findExtension(this.keymap),
    ];
    const forSide = (side: Side): Extension[] => [
      ...common,
      this.commentable
        ? [comments(side), selectionExtension(this.selectionHandlers(side))]
        : lineNumbers(),
      side === "new" ? lineMenuExtension((at, range) => this.lineMenu.open(at, range)) : [],
      side === "new" && editable
        ? [
            history(),
            keymap.of([
              {
                key: "Mod-s",
                run: () => {
                  this.save();
                  return true;
                },
              },
              ...defaultKeymap,
              ...historyKeymap,
              indentWithTab,
            ]),
            EditorView.updateListener.of((update) => this.edited(update)),
            this.access.of(EditorState.readOnly.of(!untracked(this.writable))),
          ]
        : EditorState.readOnly.of(true),
    ];
    const collapse = { margin: 3, minSize: 4 };
    if (layout === "inline") {
      this.view = new EditorView({
        parent: this.host.nativeElement,
        doc: next,
        extensions: [
          ...forSide("new"),
          unifiedMergeView({
            original: old,
            collapseUnchanged: collapse,
            mergeControls: false,
            highlightChanges: true,
            gutter: true,
          }),
        ],
      });
    } else {
      this.merge = new MergeView({
        parent: this.host.nativeElement,
        a: { doc: old, extensions: forSide("old") },
        b: { doc: next, extensions: forSide("new") },
        collapseUnchanged: collapse,
        highlightChanges: true,
        gutter: true,
      });
    }
    this.rebase();
    this.pushComments();
    this.pushFindings();
    this.restoreDraft();
    if (this.revealed) revealLines(this.active(), this.revealed.line);
    const generation = this.generation;
    void loadLanguage(path).then((support) => {
      if (!support || generation !== this.generation) return;
      const effects = language.reconfigure(support);
      for (const view of [this.view, this.merge?.a, this.merge?.b]) view?.dispatch({ effects });
    });
  }

  private dispose(): void {
    this.generation++;
    this.view?.destroy();
    this.merge?.destroy();
    this.view = null;
    this.merge = null;
  }
}
