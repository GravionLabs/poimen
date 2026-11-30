import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  ElementRef,
  EventEmitter,
  HostListener,
  Injector,
  Input,
  Output,
  ViewChild,
  computed,
  effect,
  inject,
  signal,
  untracked,
} from "@angular/core";
import {
  HxButton,
  HxField,
  HxInput,
  HxMessage,
  HxTooltip,
  HxTree,
  HxTreeNodeTemplate,
  type HxTreeNode,
  type HxTreeNodeEvent,
} from "@gravionlabs/helix-ui";
import { agentDoneWithin, statusLetter } from "../changes/changes";
import { Attention } from "../core/attention";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { LoadingRows } from "../ui/loading/loading-rows";
import { DirListings } from "./dir-listings";
import { FileTreeActions, type MenuTarget } from "./file-tree-actions";
import {
  PAGE,
  treeNodes,
  wantedDirs,
  type FileStatus,
  type RowData,
  type TreeEdit,
} from "./file-tree-model";
import { TreeView } from "./file-tree-state";
import { GitStatus } from "./git-status";
import { NameField } from "./name-field";
import { TreeEditing } from "./tree-editing";

/** A file the user picked: one click (or Enter) previews it, a double click (Ctrl+Enter) pins it. */
export interface OpenedFile {
  /** Relative to the root, with `/`. */
  path: string;
  pinned: boolean;
}

/**
 * The files below a root (ADR 0023: the one tree of the space panel, #1425, and the pane editor,
 * #1402): children load on expand, listings follow the disk, files carry their git status and
 * folders a roll-up mark, ignored files show dimmed, and a filter narrows the loaded names. A
 * click opens nothing itself: it reports the picked file in `opened`. The context menu (#1426)
 * creates, renames and deletes entries and holds the open actions.
 */
@Component({
  selector: "app-file-tree",
  imports: [
    FileTreeActions,
    HxButton,
    HxField,
    HxInput,
    HxMessage,
    HxTooltip,
    HxTree,
    HxTreeNodeTemplate,
    LoadingRows,
    NameField,
  ],
  templateUrl: "./file-tree.html",
  styleUrl: "./file-tree.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class FileTree {
  private readonly bridge = inject(TauriBridge);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);

  protected readonly rootDir = signal("");
  protected readonly state = signal(new TreeView());
  private readonly revision = signal("");

  /** The absolute path the tree starts from. Decorator inputs: the specs run without the compiler transform. */
  @Input({ required: true }) set root(value: string) {
    this.rootDir.set(value);
  }
  /** What is expanded, selected and filtered; the host owns it, so it outlives the tree. */
  @Input({ required: true }) set view(value: TreeView) {
    this.state.set(value);
  }
  /** Changes when the host knows of a git change that touched no shown file, such as a commit. */
  @Input() set gitState(value: string) {
    this.revision.set(value);
  }
  /** Offers "Open in pane editor" on files; a string is why it is disabled. */
  @Input() set paneEditorEntry(value: boolean | string) {
    this.paneEntry.set(value);
  }
  @Output() readonly opened = new EventEmitter<OpenedFile>();
  /** "Open in pane editor" of the file with this path (relative to the root). */
  @Output() readonly paneEditorRequested = new EventEmitter<string>();

  @ViewChild(HxTree) private tree?: HxTree;
  protected readonly paneEntry = signal<boolean | string>(false);
  protected readonly menu = signal<MenuTarget | null>(null);

  private readonly git = new GitStatus(this.bridge);
  private readonly listings = new DirListings(
    this.bridge,
    () => void this.git.refresh(this.rootDir()),
  );
  protected readonly editing = new TreeEditing(this.bridge, inject(Injector));
  /** The listing of the root itself; `undefined` until it arrived. */
  protected readonly rootListing = computed(() => this.listings.dirs().get(""));
  protected readonly error = computed(() => {
    const listing = this.rootListing();
    return listing && "error" in listing ? listing.error : null;
  });
  protected readonly nodes = computed(() => {
    const view = this.state();
    return treeNodes({
      listings: this.listings.dirs(),
      expanded: view.expanded(),
      showIgnored: view.showIgnored(),
      query: view.query(),
      limits: view.limits(),
      marks: this.git.marks(this.rootDir()),
      edit: this.editing.edit(),
    });
  });
  protected readonly letter = (status: FileStatus) =>
    status === "conflicted" ? "!" : statusLetter(status);

  constructor() {
    effect(() => {
      const root = this.rootDir();
      const view = this.state();
      const wanted = wantedDirs(this.listings.dirs(), view.expanded(), view.showIgnored());
      untracked(() => {
        if (root) this.listings.sync(root, wanted);
      });
    });
    // A name typed for one tree never goes to another.
    effect(() => {
      this.rootDir();
      this.state();
      untracked(() => {
        this.editing.cancel();
        this.menu.set(null);
      });
    });
    effect(() => {
      const root = this.rootDir();
      this.revision();
      untracked(() => void this.git.refresh(root));
    });
    const attention = inject(Attention);
    const store = inject(SpacesStore);
    effect(() => {
      const changes = attention.lastChanges();
      untracked(() => {
        if (agentDoneWithin(changes, store.panes(), this.rootDir())) {
          void this.git.refresh(this.rootDir());
        }
      });
    });
    const destroyed = inject(DestroyRef);
    destroyed.onDestroy(() => this.listings.destroy());
    if (typeof window !== "undefined") {
      const onFocus = () => void this.git.refresh(this.rootDir());
      window.addEventListener("focus", onFocus);
      destroyed.onDestroy(() => window.removeEventListener("focus", onFocus));
    }
  }

  protected retry(): void {
    this.listings.retry("");
  }

  protected setExpanded(event: HxTreeNodeEvent, open: boolean): void {
    this.state().setExpanded(event.node.key, open);
  }

  protected select(selection: unknown): void {
    if (typeof selection === "string") this.state().selected.set(selection);
  }

  /** A click on a row: a file opens, a folder opens or closes, "Show more" shows more. */
  protected activate(node: HxTreeNode, pinned = false): void {
    const data = node.data as RowData;
    if (data.type === "new") return;
    if (data.type === "more") {
      this.state().limits.update((limits) =>
        new Map(limits).set(data.dir, (limits.get(data.dir) ?? PAGE) + PAGE),
      );
    } else if (data.entry.kind === "dir") {
      this.tree?.toggle(node.key);
    } else {
      this.opened.emit({ path: node.key, pinned });
    }
  }

  /** A double click pins a file; for the rest its two clicks already did everything. */
  protected pin(node: HxTreeNode): void {
    const data = node.data as RowData;
    if (data.type === "entry" && data.entry.kind !== "dir") this.activate(node, true);
  }

  /** Enter and Space act like a click on the focused row; with Ctrl or Cmd they pin. */
  protected treeKeydown(event: KeyboardEvent): void {
    if (event.key !== "Enter" && event.key !== " ") return;
    const item = (event.target as HTMLElement).closest("[role=treeitem]");
    const key = item?.getAttribute("data-key");
    const node = key == null ? undefined : find(this.nodes(), key);
    if (!node) return;
    event.preventDefault();
    this.state().selected.set(node.key);
    this.activate(node, event.ctrlKey || event.metaKey);
  }

  /** The menu of the row under the pointer, or of the root beside the rows. */
  @HostListener("contextmenu", ["$event"])
  protected openMenu(event: MouseEvent): void {
    const target = event.target as HTMLElement;
    // A text field keeps the menu of the system.
    if (!this.rootListing() || this.error() || target.closest("input, .bar")) return;
    const item = target.closest("[role=treeitem]");
    const key = item?.getAttribute("data-key");
    const node = key == null ? undefined : find(this.nodes(), key);
    const data = node?.data as RowData | undefined;
    if (data && data.type !== "entry") return;
    event.preventDefault();
    if (node) this.state().selected.set(node.key);
    // The keyboard (Shift+F10) reports no point: the menu opens at the row.
    const box = event.clientX || event.clientY ? null : item?.getBoundingClientRect();
    this.menu.set({
      path: node?.key ?? "",
      kind: data?.entry.kind ?? "dir",
      changed: !!data?.status,
      at: box ? { x: box.left, y: box.bottom } : { x: event.clientX, y: event.clientY },
    });
  }

  protected startEdit(edit: TreeEdit): void {
    // A new entry shows inside its folder.
    if (edit.type === "new" && edit.dir) {
      this.state().setExpanded(edit.dir, true);
      // `hx-tree` reads `expanded` of a node only the first time it sees it.
      this.tree?.expand(edit.dir);
    }
    this.editing.start(edit);
  }

  /** The keys of the name field are its own, not the tree's. */
  protected nameKey(event: KeyboardEvent): void {
    event.stopPropagation();
    if (event.key === "Enter") {
      event.preventDefault();
      void this.editing.submit(this.rootDir(), this.state());
    } else if (event.key === "Escape") {
      event.preventDefault();
      this.editing.cancel();
    }
  }

  /**
   * Focus that moved elsewhere ends the edit. Without a new target the row was only moved in the
   * document (a change on disk), and the field stays.
   */
  protected nameBlur(event: FocusEvent): void {
    if (event.relatedTarget) this.editing.cancel();
  }

  protected setQuery(event: Event): void {
    this.state().query.set((event.target as HTMLInputElement).value);
  }

  /** Escape in the filter field clears it. */
  protected filterKey(event: KeyboardEvent): void {
    if (event.key !== "Escape" || this.state().query() === "") return;
    event.stopPropagation();
    this.state().query.set("");
    (event.target as HTMLInputElement).value = "";
  }

  /** Cmd/Ctrl+F in the tree moves to the filter field. */
  @HostListener("keydown", ["$event"])
  protected onViewKey(event: KeyboardEvent): void {
    if (!(event.metaKey || event.ctrlKey) || event.altKey || event.key.toLowerCase() !== "f")
      return;
    const filter = this.host.nativeElement.querySelector<HTMLInputElement>("input.filter");
    event.preventDefault();
    filter?.focus();
    filter?.select();
  }
}

function find(nodes: readonly HxTreeNode[], key: string): HxTreeNode | undefined {
  for (const node of nodes) {
    if (node.key === key) return node;
    const below = find(node.children ?? [], key);
    if (below) return below;
  }
  return undefined;
}
