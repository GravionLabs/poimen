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
} from "@angular/core";
import { HxButton } from "@gravionlabs/helix-ui";
import { HxTheme } from "@gravionlabs/helix-ui";
import { EditorState } from "@codemirror/state";
import { EditorView, lineNumbers } from "@codemirror/view";
import { diffHighlight, loadLanguage } from "./diff-language";
import { diffThemeRules } from "./diff-editor";
import { conflictExtension, conflictThemeRules } from "./conflict-extension";
import { parseConflicts } from "./conflict-markers";
import type { DiffJump } from "./changes";
import { Compartment } from "@codemirror/state";

/** The count of the toolbar: "2 of 5". */
export function conflictCount(active: number, total: number): string {
  return `${active + 1} of ${total}`;
}

/**
 * A conflicted file (#1327): the working tree text with the current, base and incoming parts
 * colored, the marker lines labeled, `n`/`p` and buttons to jump between the conflicts. Read-only.
 */
@Component({
  selector: "app-conflict-view",
  imports: [HxButton],
  templateUrl: "./conflict-view.html",
  styles: `
    :host {
      display: flex;
      flex-direction: column;
      min-height: 0;
      min-width: 0;
      overflow: hidden;
    }
    .bar {
      display: flex;
      align-items: center;
      gap: 0.5rem;
      padding: 0.25rem 0.5rem;
    }
    .editor {
      flex: 1;
      min-height: 0;
    }
    :host ::ng-deep .editor > .cm-editor {
      height: 100%;
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ConflictView {
  private readonly text = signal("");
  private readonly index = signal(0);
  private jumpBound = false;
  private readonly filePath = signal("");
  // Decorator inputs: the specs run without Angular's compiler transform.
  @Input({ required: true }) set content(value: string) {
    this.text.set(value);
    // Another file starts at its first conflict.
    this.index.set(0);
  }
  @Input() set path(value: string) {
    this.filePath.set(value);
  }
  @Input() set jump(request: DiffJump | null) {
    // The request present at the first binding is the last `n`/`p` of an earlier file: not ours.
    if (!this.jumpBound) {
      this.jumpBound = true;
      return;
    }
    if (request?.step === "next") this.step(1);
    else if (request?.step === "previous") this.step(-1);
  }
  /** "Stage" of a file without markers left. */
  @Output() readonly staged = new EventEmitter<void>();

  protected readonly conflicts = computed(() => parseConflicts(this.text()));
  protected readonly active = computed(() =>
    Math.min(this.index(), Math.max(0, this.conflicts().length - 1)),
  );
  protected readonly count = computed(() =>
    conflictCount(this.active(), this.conflicts().length),
  );

  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);
  private readonly hxTheme = inject(HxTheme);
  private view: EditorView | null = null;
  private generation = 0;

  constructor() {
    effect(() => {
      const text = this.text();
      const dark = this.hxTheme.dark();
      const path = this.filePath();
      this.build(text, dark, path);
    });
    inject(DestroyRef).onDestroy(() => this.dispose());
  }

  /** Moves to the next (1) or previous (-1) conflict, wrapping around, and scrolls to it. */
  step(direction: 1 | -1): void {
    const total = this.conflicts().length;
    if (!total) return;
    this.index.set((this.active() + direction + total) % total);
    this.reveal();
  }

  private reveal(): void {
    const view = this.view;
    const conflict = this.conflicts()[this.active()];
    if (!view || !conflict || conflict.start > view.state.doc.lines) return;
    const from = view.state.doc.line(conflict.start).from;
    view.dispatch({
      selection: { anchor: from },
      effects: EditorView.scrollIntoView(from, { y: "start", yMargin: 8 }),
    });
  }

  private build(text: string, dark: boolean, path: string): void {
    this.dispose();
    const language = new Compartment();
    const parent =
      this.host.nativeElement.querySelector(".editor") ??
      this.host.nativeElement;
    this.view = new EditorView({
      parent,
      doc: text,
      extensions: [
        language.of([]),
        diffHighlight(),
        lineNumbers(),
        EditorState.readOnly.of(true),
        EditorView.theme(
          { ...diffThemeRules(), ...conflictThemeRules() },
          { dark },
        ),
        EditorView.lineWrapping,
        conflictExtension(() => this.active()),
      ],
    });
    this.reveal();
    const generation = this.generation;
    void loadLanguage(path).then((support) => {
      if (!support || generation !== this.generation) return;
      this.view?.dispatch({ effects: language.reconfigure(support) });
    });
  }

  private dispose(): void {
    this.generation++;
    this.view?.destroy();
    this.view = null;
  }
}
