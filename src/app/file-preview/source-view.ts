import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  ElementRef,
  EventEmitter,
  Input,
  Output,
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
import { Compartment, EditorState, type Extension } from "@codemirror/state";
import { EditorView, keymap, lineNumbers } from "@codemirror/view";
import { diffThemeRules } from "../changes/diff-editor";
import { diffHighlight, loadLanguage } from "../changes/diff-language";
import { PreviewSelections } from "../core/preview-selection";

/** The user's or a reload's change of the text, with the editor state that holds the history. */
export interface SourceEdit {
  text: string;
  history: unknown;
}

// Shared by every view, so a stored state can be reconfigured by the next one.
const language = new Compartment();
const theme = new Compartment();
const access = new Compartment();

const themeOf = (dark: boolean) => EditorView.theme(diffThemeRules(), { dark });
const accessOf = (editable: boolean): Extension => [
  EditorState.readOnly.of(!editable),
  EditorView.editable.of(editable),
  // Without it a read-only text takes no focus, and a click in it drops the focus of its
  // surroundings (the shortcuts of the pane editor, #1403).
  editable ? [] : EditorView.contentAttributes.of({ tabindex: "0" }),
];

/** The one range that turns `from` into `to`, so cursor and scroll position stay around it. */
export function replacement(from: string, to: string) {
  const max = Math.min(from.length, to.length);
  let start = 0;
  while (start < max && from[start] === to[start]) start++;
  let end = 0;
  while (end < max - start && from[from.length - 1 - end] === to[to.length - 1 - end]) end++;
  return { from: start, to: from.length - end, insert: to.slice(start, to.length - end) };
}

/**
 * The source of one file with the syntax highlighting of the diff editor (same theme rules and
 * language loading), read-only unless `editable`. A new `text` of the same file replaces what
 * differs as one step of the undo history. `history` continues an earlier view of the file.
 */
@Component({
  selector: "app-source-view",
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
        this.view?.dispatch({ effects: access.reconfigure(accessOf(editable)) });
        if (editable) this.view?.focus();
      });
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
          lineNumbers(),
          history(),
          keymap.of([...defaultKeymap, ...historyKeymap, indentWithTab]),
          access.of(accessOf(editable)),
          theme.of(themeOf(dark)),
          EditorView.lineWrapping,
        ],
      });
    const view = new EditorView({
      parent: this.host.nativeElement,
      state,
      // Not an extension: the state outlives this component.
      dispatchTransactions: (transactions, target) => {
        target.update(transactions);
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
      effects: [access.reconfigure(accessOf(editable)), theme.reconfigure(themeOf(dark))],
    });
    if (editable) view.focus();
    const generation = this.generation;
    void loadLanguage(path).then((support) => {
      if (support && generation === this.generation) {
        view.dispatch({ effects: language.reconfigure(support) });
      }
    });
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
