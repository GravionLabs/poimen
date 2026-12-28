import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  ElementRef,
  EventEmitter,
  Input,
  Output,
  computed,
  effect,
  inject,
  signal,
  untracked,
} from "@angular/core";
import { HxTheme } from "@gravionlabs/helix-ui";
import {
  defaultKeymap,
  history,
  historyKeymap,
  indentWithTab,
  isolateHistory,
} from "@codemirror/commands";
import {
  ChangeSet,
  Compartment,
  EditorState,
  type Extension,
  type Text,
  type Transaction,
} from "@codemirror/state";
import { EditorView, keymap, lineNumbers } from "@codemirror/view";
import {
  commentExtension,
  selectionExtension,
  setComments,
  setDraft,
  emptyInput,
  movedLines,
  type DiffComment,
  type Draft,
  type DraftInput,
  type SelectionHandlers,
  type SelectionRange,
} from "../changes/comment-extension";
import { diffThemeRules } from "../changes/diff-theme";
import { replacement } from "../changes/replacement";
import { diffHighlight, loadLanguage } from "../changes/diff-language";
import type { NewComment } from "../changes/line-comments";
import { Keymap } from "../core/keymap";
import { SpaceActions } from "../core/space-actions";
import { findExtension } from "./find-extension";
import { LineMenu, lineMenuExtension } from "./line-menu";
import { RemoteSources } from "./remote-url";
import { PreviewSelections } from "../core/preview-selection";
import { ContextMenu } from "../ui/context-menu/context-menu";
import { fileName } from "./preview-model";
import { plainGroups } from "../ui/context-menu/menu-model";

/** The user's or a reload's change of the text, with the editor state that holds the history. */
export interface SourceEdit {
  text: string;
  history: unknown;
}

// Shared by every view, so a stored state can be reconfigured by the next one.
const language = new Compartment();
const theme = new Compartment();
const access = new Compartment();
const gutter = new Compartment();

const themeOf = (dark: boolean) => EditorView.theme(diffThemeRules(), { dark });
const accessOf = (path: string, editable: boolean): Extension => [
  EditorState.readOnly.of(!editable),
  EditorView.editable.of(editable),
  // Without it a read-only text takes no focus, and a click in it drops the focus of its
  // surroundings (the shortcuts of the pane editor, #1403).
  editable ? [] : EditorView.contentAttributes.of({ tabindex: "0" }),
  EditorView.contentAttributes.of({ "aria-label": `Source of ${fileName(path)}` }),
];

/**
 * The source of one file with the syntax highlighting of the diff editor (same theme rules and
 * language loading), read-only unless `editable`. A new `text` of the same file replaces what
 * differs as one step of the undo history. `history` continues an earlier view of the file.
 */
@Component({
  selector: "app-source-view",
  imports: [ContextMenu],
  templateUrl: "./source-view.html",
  styles: `
    :host {
      display: block;
      min-height: 0;
      min-width: 0;
      overflow: hidden;
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class SourceView {
  // Decorator inputs: the specs run without Angular's compiler transform.
  private readonly source = signal("");
  private readonly filePath = signal("");
  private readonly canEdit = signal(false);
  @Input({ required: true }) set text(value: string) {
    this.source.set(value);
  }
  @Input() set path(value: string) {
    this.filePath.set(value);
  }
  @Input() set editable(value: boolean) {
    this.canEdit.set(value);
  }
  private readonly commentsOn = signal(false);
  /** Line comments and "Send to agent" on a selection (the preview tab of a worktree's file). */
  @Input() set commentable(value: boolean) {
    this.commentsOn.set(value);
  }
  private readonly repo = signal<string | null>(null);
  /** The git directory the file lies in; without it the line menu copies only the full path. */
  @Input() set repoDir(value: string | null) {
    this.repo.set(value);
  }
  private readonly shown = signal<readonly DiffComment[]>([]);
  /** The pending comments of the file, shown as boxes below their lines. */
  @Input() set comments(value: readonly DiffComment[] | null) {
    this.shown.set(value ?? []);
  }
  /** A comment written in the draft box. */
  @Output() readonly commentAdded = new EventEmitter<NewComment>();
  /** "Send to agent" on a selection: the comment, its note empty. */
  @Output() readonly selectionSent = new EventEmitter<NewComment>();
  private readonly wanted = signal<{ line: number; column: number } | null>(null);
  /** Puts the cursor there (1-based, kept inside the text) and scrolls to it. */
  @Input() set position(value: { line: number; column: number } | null) {
    this.wanted.set(value);
  }
  @Output() readonly positioned = new EventEmitter<void>();
  /** The `history` of an earlier `edited` of this file; read when the view is built. */
  @Input() history: unknown;
  @Output() readonly edited = new EventEmitter<SourceEdit>();
  private readonly top = signal<number | null>(null);
  /** The scroll position (px) to restore once the text is shown; `null` for the top. */
  @Input() set scroll(value: number | null) {
    this.top.set(value);
  }
  /** The scroll position (px) after a scroll; not reported before a restore is applied. */
  @Output() readonly scrolled = new EventEmitter<number>();

  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);
  private readonly hxTheme = inject(HxTheme);
  private readonly selections = inject(PreviewSelections);
  private readonly keymap = inject(Keymap);
  protected readonly lineMenu = new LineMenu(
    () => {
      const dir = this.repo()?.replace(/\/+$/, "") ?? null;
      const path = this.filePath();
      const inside = dir !== null && path.startsWith(`${dir}/`);
      return {
        dir: inside ? dir : null,
        path,
        relative: inside ? path.slice(dir.length + 1) : path,
      };
    },
    () => this.view?.state ?? null,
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
  private picked: SelectionRange | null = null;
  private draft: (Draft & { selected?: string | null }) | null = null;
  private anchor: number | null = null;
  private view: EditorView | null = null;
  private builtFor: string | null = null;
  private generation = 0;

  constructor() {
    effect(() => {
      const path = this.filePath();
      const text = this.source();
      untracked(() => {
        if (!this.view || this.builtFor !== path) this.build(path, text);
        this.show(text);
      });
    });
    effect(() => {
      const dark = this.hxTheme.dark();
      untracked(() => this.view?.dispatch({ effects: theme.reconfigure(themeOf(dark)) }));
    });
    effect(() => {
      const editable = this.canEdit();
      untracked(() => {
        this.view?.dispatch({ effects: access.reconfigure(accessOf(this.filePath(), editable)) });
        if (editable) this.view?.focus();
      });
    });
    effect(() => {
      this.commentsOn();
      untracked(() => this.configureGutter());
    });
    effect(() => {
      this.shown();
      untracked(() => this.pushComments());
    });
    // After the effect above: the view and its text are there.
    effect(() => {
      const at = this.wanted();
      if (at) untracked(() => this.reveal(at.line, at.column));
    });
    inject(DestroyRef).onDestroy(() => this.dispose());
  }

  private build(path: string, text: string): void {
    this.dispose();
    this.builtFor = path;
    const stored = this.history instanceof EditorState ? this.history : null;
    const dark = this.hxTheme.dark();
    const editable = this.canEdit();
    const state =
      stored ??
      EditorState.create({
        doc: text,
        extensions: [
          language.of([]),
          diffHighlight(),
          gutter.of(lineNumbers()),
          history(),
          keymap.of([...defaultKeymap, ...historyKeymap, indentWithTab]),
          access.of(accessOf(path, editable)),
          theme.of(themeOf(dark)),
          EditorView.lineWrapping,
          findExtension(this.keymap),
        ],
      });
    const view = new EditorView({
      parent: this.host.nativeElement,
      state,
      // Not an extension: the state outlives this component.
      dispatchTransactions: (transactions, target) => {
        const before = target.state.doc;
        target.update(transactions);
        this.moveDraft(transactions, before, target.state.doc);
        if (transactions.some((t) => t.selection || t.docChanged)) this.reportSelection(target);
        if (transactions.some((t) => t.docChanged)) {
          const next = target.state.doc.toString();
          this.source.set(next);
          this.edited.emit({ text: next, history: target.state });
        }
      },
    });
    this.view = view;
    const top = this.top();
    let restored = top === null;
    view.scrollDOM.addEventListener(
      "scroll",
      () => {
        if (restored) this.scrolled.emit(view.scrollDOM.scrollTop);
      },
      { passive: true },
    );
    if (top !== null) {
      view.requestMeasure({
        read: () => null,
        write: () => {
          view.scrollDOM.scrollTop = top;
          restored = true;
        },
      });
    }
    view.dispatch({
      effects: [access.reconfigure(accessOf(path, editable)), theme.reconfigure(themeOf(dark))],
    });
    if (editable) view.focus();
    this.configureGutter();
    this.pushComments();
    const generation = this.generation;
    void loadLanguage(path).then((support) => {
      if (support && generation === this.generation) {
        view.dispatch({ effects: language.reconfigure(support) });
      }
    });
  }

  /** The lines of the draft follow their text, as the box does. */
  private moveDraft(transactions: readonly Transaction[], before: Text, after: Text): void {
    const draft = this.draft;
    if (!draft || before === after) return;
    const changes = transactions.reduce(
      (all, t) => all.compose(t.changes),
      ChangeSet.empty(before.length),
    );
    const lines = movedLines(changes, before, after, draft.start, draft.end);
    if (this.anchor !== null) this.anchor += lines.start - draft.start;
    this.draft = { ...draft, ...lines };
  }

  /** Line numbers, with the comment gutter and the selection menu when comments are on. */
  private configureGutter(): void {
    const on = this.commentsOn();
    this.draft = null;
    this.anchor = null;
    this.view?.dispatch({
      effects: gutter.reconfigure(
        on
          ? [
              commentExtension({
                line: (line, shift) => this.lineClicked(line, shift),
                save: (text) => this.saveDraft(text),
                cancel: () => this.cancelDraft(),
                finding: () => undefined,
              }),
              selectionExtension(this.selectionHandlers()),
              lineMenuExtension((at, range) => this.lineMenu.open(at, range)),
            ]
          : lineMenuExtension((at, range) => this.lineMenu.open(at, range)),
      ),
    });
    if (on) this.pushComments();
  }

  private pushComments(): void {
    if (!this.commentsOn()) return;
    this.view?.dispatch({ effects: setComments.of(this.shown()) });
  }

  private pushDraft(): void {
    this.view?.dispatch({ effects: setDraft.of(this.draft) });
  }

  private lineClicked(line: number, shift: boolean): void {
    const anchor = this.anchor;
    if (shift && anchor !== null && this.draft) {
      const range = { start: Math.min(anchor, line), end: Math.max(anchor, line) };
      // The extended range is the same draft: what is typed stays.
      this.draft = { ...range, input: this.draft.input };
    } else {
      this.anchor = line;
      this.draft = { start: line, end: line, input: this.inputFor(line, line) };
    }
    this.pushDraft();
  }

  /** The typed text of the open draft when it is for these lines, else an empty one. */
  private inputFor(start: number, end: number): DraftInput {
    const open = this.draft;
    return open?.start === start && open.end === end ? open.input : emptyInput();
  }

  private quoteOf(start: number, end: number): string {
    const doc = this.view?.state.doc;
    if (!doc || start < 1 || end > doc.lines) return "";
    return Array.from({ length: end - start + 1 }, (_, i) => doc.line(start + i).text).join("\n");
  }

  private commentOf(selection: SelectionRange, text: string): NewComment {
    return {
      path: this.filePath(),
      side: "new",
      start: selection.start,
      end: selection.end,
      quote: selection.quote,
      ...(selection.selected ? { selected: selection.selected } : {}),
      text,
    };
  }

  private saveDraft(text: string): void {
    const draft = this.draft;
    const value = text.trim();
    if (!draft || !value) return;
    const quote = this.quoteOf(draft.start, draft.end);
    this.cancelDraft();
    this.commentAdded.emit(
      this.commentOf(
        { start: draft.start, end: draft.end, quote, selected: draft.selected ?? null },
        value,
      ),
    );
  }

  private cancelDraft(): void {
    this.draft = null;
    this.anchor = null;
    this.pushDraft();
  }

  private selectionHandlers(): SelectionHandlers {
    return {
      menu: (at, selection) => {
        this.picked = selection;
        this.menuAt.set(at);
      },
      key: (event, selection) => {
        if (!selection || !this.keymap.is("sendSelectionToAgent", event)) return false;
        event.preventDefault();
        this.selectionSent.emit(this.commentOf(selection, ""));
        return true;
      },
    };
  }

  protected pickMenu(id: string): void {
    this.menuAt.set(null);
    const selection = this.picked;
    this.picked = null;
    if (!selection) return;
    if (id === "send") {
      this.selectionSent.emit(this.commentOf(selection, ""));
    } else if (id === "add") {
      this.anchor = selection.start;
      const { start, end, selected } = selection;
      this.draft = { start, end, selected, input: this.inputFor(start, end) };
      this.pushDraft();
    }
  }

  /** Tells `PreviewSelections` what is selected (`{selection}` of an agent script, #1094). */
  private reportSelection(view: EditorView): void {
    const { from, to } = view.state.selection.main;
    this.selections.set(this.filePath(), from === to ? "" : view.state.sliceDoc(from, to));
  }

  private show(text: string): void {
    const view = this.view;
    if (!view) return;
    const shown = view.state.doc.toString();
    if (shown === text) return;
    view.dispatch({
      changes: replacement(shown, text),
      annotations: isolateHistory.of("full"),
    });
  }

  private reveal(line: number, column: number): void {
    const view = this.view;
    if (!view) return;
    const { doc } = view.state;
    const row = doc.line(Math.min(Math.max(line, 1), doc.lines));
    const anchor = row.from + Math.min(Math.max(column - 1, 0), row.length);
    view.dispatch({
      selection: { anchor },
      effects: EditorView.scrollIntoView(anchor, { y: "center" }),
    });
    this.positioned.emit();
  }

  private dispose(): void {
    this.generation++;
    if (this.builtFor !== null) this.selections.set(this.builtFor, "");
    this.view?.destroy();
    this.view = null;
    this.builtFor = null;
  }
}
