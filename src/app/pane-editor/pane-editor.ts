import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  Input,
  computed,
  effect,
  inject,
  signal,
  untracked,
} from "@angular/core";
import { HxButton, HxMessage } from "@gravionlabs/helix-ui";
import { Keymap } from "../core/keymap";
import { joinPath } from "../core/path";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { FileTree } from "../file-tree/file-tree";
import { PaneEditorFile } from "./file-view";
import {
  PaneEditorStates,
  TREE_MAX_WIDTH,
  TREE_MIN_WIDTH,
  type PaneEditorState,
} from "./pane-editor-state";
import { QuickOpen } from "./quick-open";

const STEP = 10;

/**
 * The editor tab of one pane (`editor:<paneId>`, #1402, ADR 0023): the file tree of the pane's root
 * (`fs_pane_root`) on the left and the picked file, read only, on the right. The root does not
 * follow the pane by itself: when the pane works elsewhere, a bar offers to switch.
 */
@Component({
  selector: "app-pane-editor",
  imports: [FileTree, HxButton, HxMessage, PaneEditorFile, QuickOpen],
  templateUrl: "./pane-editor.html",
  styleUrl: "./pane-editor.css",
  // Focusable, so a click anywhere in the editor gives it the keys of `quickOpen`.
  host: { tabindex: "-1", "(keydown)": "onKey($event)" },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class PaneEditor {
  private readonly bridge = inject(TauriBridge);
  private readonly store = inject(SpacesStore);
  private readonly states = inject(PaneEditorStates);
  private readonly keymap = inject(Keymap);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);

  protected readonly finding = signal(false);
  /** Where the focus was when quick open opened. */
  private returnTo: HTMLElement | null = null;

  private readonly id = signal("");
  /** The pane whose files show. A decorator input: the specs run without the compiler transform. */
  @Input({ required: true }) set paneId(value: string) {
    this.id.set(value);
  }

  protected readonly state = computed((): PaneEditorState => {
    const id = this.id();
    return untracked(() => this.states.of(id));
  });
  /** The root of the pane now; `null` until the backend answered. */
  private readonly paneRoot = signal<string | null>(null);
  protected readonly error = signal<string | null>(null);
  /** The root the pane moved to, while the tree shows another one. */
  protected readonly moved = computed(() => {
    const now = this.paneRoot();
    const shown = this.state().root();
    return now !== null && shown !== null && now !== shown ? now : null;
  });
  /** The directories of the pane: a change asks for its root again. */
  private readonly directories = computed(() => {
    const pane = this.store.panes().get(this.id());
    return pane ? JSON.stringify([pane.foreground_cwd, pane.cwd]) : null;
  });
  private sequence = 0;

  protected readonly minWidth = TREE_MIN_WIDTH;
  protected readonly maxWidth = TREE_MAX_WIDTH;
  private drag: { x: number; width: number } | null = null;

  constructor() {
    effect(() => {
      // A pane that is not in the snapshot keeps what is shown.
      if (this.directories() !== null) untracked(() => void this.resolve());
    });
  }

  protected async resolve(): Promise<void> {
    const pane = this.id();
    const turn = ++this.sequence;
    try {
      const root = await this.bridge.invoke<string>("fs_pane_root", { pane });
      if (turn !== this.sequence) return;
      this.error.set(null);
      this.paneRoot.set(root);
      if (this.state().root() === null) this.state().root.set(root);
    } catch (e) {
      if (turn !== this.sequence) return;
      this.error.set(e instanceof Error ? e.message : String(e));
    }
  }

  /** The keys of the editor and its children, so only while it has the focus. */
  protected onKey(event: KeyboardEvent): void {
    if (!this.keymap.is("quickOpen", event)) return;
    event.preventDefault();
    event.stopPropagation();
    if (this.finding() || this.state().root() === null) return;
    this.returnTo = document.activeElement as HTMLElement | null;
    this.finding.set(true);
  }

  /** Shows the file quick open picked, a path below the root, and selects it in the tree. */
  protected openFound(path: string): void {
    const state = this.state();
    state.file.set(path);
    state.tree().selected.set(path.slice(joinPath(state.root()!, "").length));
    // The editor keeps the focus, so the shortcut works again.
    this.returnTo = null;
    this.closeFinding();
  }

  protected closeFinding(): void {
    this.finding.set(false);
    const target = this.returnTo?.isConnected ? this.returnTo : this.host.nativeElement;
    this.returnTo = null;
    target.focus();
  }

  /** Shows the file the tree reported; its path is relative to `root`. */
  protected show(root: string, path: string): void {
    this.state().position.set(null);
    this.state().file.set(joinPath(root, path));
  }

  protected switchRoot(root: string): void {
    this.state().switchTo(root);
  }

  private resize(width: number): void {
    this.state().treeWidth.set(Math.max(TREE_MIN_WIDTH, Math.min(TREE_MAX_WIDTH, width)));
  }

  protected dragStart(event: PointerEvent): void {
    if (event.button > 0) return;
    this.drag = { x: event.clientX, width: this.state().treeWidth() };
    (event.target as HTMLElement).setPointerCapture?.(event.pointerId);
    event.preventDefault();
  }

  protected dragMove(event: PointerEvent): void {
    if (this.drag) this.resize(this.drag.width + event.clientX - this.drag.x);
  }

  protected dragEnd(event: PointerEvent): void {
    if (!this.drag) return;
    this.drag = null;
    (event.target as HTMLElement).releasePointerCapture?.(event.pointerId);
  }

  protected resizeKey(event: KeyboardEvent): void {
    const width = this.state().treeWidth();
    const step = STEP * (event.shiftKey ? 4 : 1);
    const targets: Record<string, number> = {
      ArrowLeft: width - step,
      ArrowRight: width + step,
      Home: TREE_MIN_WIDTH,
      End: TREE_MAX_WIDTH,
    };
    const target = targets[event.key];
    if (target === undefined) return;
    event.preventDefault();
    this.resize(target);
  }
}
