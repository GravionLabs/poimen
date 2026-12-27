import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  ElementRef,
  Input,
  computed,
  effect,
  inject,
  signal,
  untracked,
} from "@angular/core";
import { HxButton, HxMessage } from "@gravionlabs/helix-ui";
import { Attention } from "../core/attention";
import { EditorDocuments, MISSING } from "../core/editor-documents";
import { EditorTabs, paneEditorTab } from "../core/editor-tabs";
import { ExternalEditor } from "../core/external-editor";
import { Keymap } from "../core/keymap";
import { joinPath } from "../core/path";
import { SpacesStore } from "../core/spaces-store";
import { UiState } from "../core/ui-state";
import { TauriBridge } from "../core/tauri";
import { UnsavedChanges } from "../core/unsaved-changes";
import { previewTitles } from "../file-preview/preview-model";
import { FileTree, type OpenedFile } from "../file-tree/file-tree";
import { fileLetter } from "../file-tree/file-tree-model";
import type { FsChanged } from "../file-tree/file-watch";
import { PrBases } from "../changes/pr-base";
import { GitStatus } from "../file-tree/git-status";
import { PaneEditorFile } from "./file-view";
import {
  PaneEditorStates,
  TREE_MAX_WIDTH,
  TREE_MIN_WIDTH,
  type PaneEditorState,
} from "./pane-editor-state";
import { QuickOpen } from "./quick-open";
import {
  TabBar,
  type TabBarItem,
  type TabBarMenuItem,
} from "../ui/helix-candidates/tab-bar/tab-bar";

const STEP = 10;

/**
 * The editor tab of one pane (`editor:<paneId>`, #1402, ADR 0023): the file tree of the pane's root
 * (`fs_pane_root`) on the left and the tabs of the opened files with the active one on the right
 * (#1406). The root does not
 * follow the pane by itself: when the pane works elsewhere, a bar offers to switch.
 */
@Component({
  selector: "app-pane-editor",
  imports: [FileTree, HxButton, HxMessage, PaneEditorFile, QuickOpen, TabBar],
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
  private readonly layouts = inject(UiState).paneEditors;
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);

  private readonly documents = inject(EditorDocuments);
  private readonly unsaved = inject(UnsavedChanges);
  private readonly editor = inject(EditorTabs);
  private readonly externalEditor = inject(ExternalEditor);
  /** Shared with the tree, so the marks of the file tabs follow its reads. */
  protected readonly git = new GitStatus(this.bridge, inject(PrBases));

  protected readonly finding = signal(false);
  /** Where the focus was when quick open opened. */
  private returnTo: HTMLElement | null = null;

  protected readonly id = signal("");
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
  protected readonly working = computed(
    () => this.store.panes().get(this.id())?.agent_status === "working",
  );

  protected readonly fileTabs = computed((): TabBarItem[] => {
    const files = this.state().files();
    const dirty = this.documents.dirtyPaths();
    const titles = previewTitles(files.map((f) => f.path));
    const root = this.state().root();
    const marks = root === null ? null : this.git.marks(root).files;
    const mark = (path: string) => {
      const relative = this.below(path);
      const status = relative === null ? undefined : marks?.get(relative);
      return status && { letter: fileLetter(status), kind: status, label: status };
    };
    return files.map(({ path, pinned }) => ({
      id: path,
      status: mark(path),
      label: titles.get(path) ?? path,
      title: path,
      preview: !pinned,
      dirty: dirty.includes(path),
    }));
  });
  protected readonly fileMenu: readonly TabBarMenuItem[] = [
    {
      action: "changes",
      label: "Show in Changes",
      appliesTo: (path) => this.changedPath(path) !== null,
    },
    { action: "external", label: "Open in external editor" },
  ];

  protected readonly minWidth = TREE_MIN_WIDTH;
  protected readonly maxWidth = TREE_MAX_WIDTH;
  private drag: { x: number; width: number } | null = null;

  constructor() {
    const attention = inject(Attention);
    effect(() => {
      const done = attention
        .lastChanges()
        .some((c) => c.paneId === this.id() && c.status === "done");
      if (done) untracked(() => this.readChanges());
    });
    // The tree reads for the folders it watches; a file view watches its folder on its own.
    let unlisten: (() => void) | undefined;
    let destroyed = false;
    void this.bridge
      .listen<FsChanged>("fs-changed", (event) => {
        if (event.root === this.state().root()) this.readChanges();
      })
      .then((stop) => (destroyed ? stop() : (unlisten = stop)));
    inject(DestroyRef).onDestroy(() => {
      destroyed = true;
      unlisten?.();
    });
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
      if (this.state().root() === null) {
        this.state().root.set(root);
        await this.restore(root);
      }
    } catch (e) {
      if (turn !== this.sequence) return;
      this.error.set(e instanceof Error ? e.message : String(e));
    }
  }

  /** Brings back the layout stored for this pane when it works in the same root (#1407). */
  private async restore(root: string): Promise<void> {
    const stored = this.layouts.stored()[this.id()];
    await this.state().restore(root, stored?.root === root ? stored : undefined, (path) =>
      this.exists(path),
    );
  }

  /** Whether the file is there: only a missing one is gone, any other failure keeps its tab. */
  private async exists(path: string): Promise<boolean> {
    try {
      await this.bridge.invoke("preview_read", { path });
      return true;
    } catch (e) {
      return !(e instanceof Error ? e.message : String(e)).includes(MISSING);
    }
  }

  protected setScroll(path: string, top: number): void {
    this.state().setScroll(path, top);
  }

  /** The keys of the editor and its children, so only while it has the focus. */
  protected onKey(event: KeyboardEvent): void {
    const file = this.state().file();
    const save = (event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey;
    if (save && event.key.toLowerCase() === "s" && file !== null) {
      event.preventDefault();
      const writer = this.documents.document(file)?.writer;
      if (!writer || writer === paneEditorTab(this.id())) void this.documents.save(file);
      return;
    }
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
    this.unsaved.openFile(this.id(), path, false);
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
  protected show(root: string, file: OpenedFile): void {
    this.state().position.set(null);
    this.unsaved.openFile(this.id(), joinPath(root, file.path), file.pinned);
  }

  protected closeFile(path: string): void {
    void this.unsaved.closeFiles(this.id(), [path]);
  }

  /** The tabs of the old root close first: nothing unsaved goes without a choice. */
  protected async switchRoot(root: string): Promise<void> {
    const state = this.state();
    const paths = state.files().map((f) => f.path);
    if (await this.unsaved.closeFiles(this.id(), paths)) state.switchTo(root);
  }

  private readChanges(): void {
    const root = this.state().root();
    if (root !== null) void this.git.refresh(root);
  }

  /** `path` below the shown root; `null` for one outside it. */
  private below(path: string): string | null {
    const root = this.state().root();
    if (root === null) return null;
    const below = joinPath(root, "");
    return path.startsWith(below) ? path.slice(below.length) : null;
  }

  /** The path of a changed file as the Changes tab names it; `null` for an unchanged one. */
  private changedPath(path: string): string | null {
    const root = this.state().root();
    const relative = this.below(path);
    if (root === null || relative === null) return null;
    return this.git.marks(root).files.has(relative) ? this.git.prefix(root) + relative : null;
  }

  protected onFileMenu(path: string, action: string): void {
    if (action === "external") {
      void this.externalEditor.open(path);
      return;
    }
    const changed = this.changedPath(path);
    if (changed !== null) this.editor.openChanges(this.state().root()!, changed);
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
