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
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { markdown } from "@codemirror/lang-markdown";
import { yamlFrontmatter } from "@codemirror/lang-yaml";
import { Compartment, EditorState, Transaction } from "@codemirror/state";
import { EditorView, keymap, lineNumbers } from "@codemirror/view";
import { diffThemeRules } from "../changes/diff-editor";
import { diffHighlight } from "../changes/diff-language";
import { Keymap } from "../core/keymap";
import { findExtension } from "../file-preview/find-extension";

const theme = new Compartment();
const themeOf = (dark: boolean) => EditorView.theme(diffThemeRules(), { dark });

/** CodeMirror keeps `\n` only; the text of the script may carry CRLF. */
const normalized = (text: string) => text.replace(/\r\n?/g, "\n");

/**
 * The whole file of an agent script (#1756): YAML front matter and Markdown body in CodeMirror,
 * with the highlighting and theme of the diff, line numbers, undo and find. `text` replaces the
 * document only when it differs, so the cursor stays on an echo of the own edit. Tab indents;
 * Escape leaves the editor (no keyboard trap).
 */
@Component({
  selector: "app-script-source-editor",
  templateUrl: "./script-source-editor.html",
  styles: `
    :host {
      display: block;
      flex: 1;
      min-height: 12rem;
      min-width: 0;
      overflow: hidden;
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ScriptSourceEditor {
  // Decorator inputs: the specs run without Angular's compiler transform.
  private readonly source = signal("");
  @Input({ required: true }) set text(value: string) {
    this.source.set(value);
  }
  /** The text after an edit of the user. */
  @Output() readonly edited = new EventEmitter<string>();

  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);
  private readonly hxTheme = inject(HxTheme);
  private readonly keys = inject(Keymap);
  private view: EditorView | null = null;

  constructor() {
    effect(() => {
      const text = normalized(this.source());
      untracked(() => {
        const view = this.view ?? this.build(text);
        const current = view.state.doc.toString();
        if (current !== text) {
          view.dispatch({
            changes: { from: 0, to: current.length, insert: text },
            annotations: Transaction.remote.of(true),
          });
        }
      });
    });
    effect(() => {
      const dark = this.hxTheme.dark();
      untracked(() => this.view?.dispatch({ effects: theme.reconfigure(themeOf(dark)) }));
    });
    inject(DestroyRef).onDestroy(() => {
      this.view?.destroy();
      this.view = null;
    });
  }

  private build(text: string): EditorView {
    const view = new EditorView({
      parent: this.host.nativeElement,
      state: EditorState.create({
        doc: text,
        extensions: [
          yamlFrontmatter({ content: markdown() }),
          diffHighlight(),
          lineNumbers(),
          history(),
          findExtension(this.keys),
          keymap.of([
            {
              key: "Escape",
              run: (target) => {
                target.contentDOM.blur();
                return true;
              },
            },
            ...defaultKeymap,
            ...historyKeymap,
            indentWithTab,
          ]),
          theme.of(themeOf(this.hxTheme.dark())),
          EditorView.lineWrapping,
          EditorView.updateListener.of((update) => {
            if (!update.docChanged) return;
            const next = update.state.doc.toString();
            // An outside text is already in `source`; only the user's edit is reported.
            if (update.transactions.every((t) => t.annotation(Transaction.remote))) return;
            this.source.set(next);
            this.edited.emit(next);
          }),
        ],
      }),
    });
    this.view = view;
    return view;
  }
}
