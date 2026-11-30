import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  ElementRef,
  EventEmitter,
  HostListener,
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
import { PAGE, treeNodes, wantedDirs, type FileStatus, type RowData } from "./file-tree-model";
import { FileTreeStates } from "./file-tree-state";
import { GitStatus } from "./git-status";

/** A file the user picked: one click (or Enter) previews it, a double click (Ctrl+Enter) pins it. */
export interface OpenedFile {
  /** Relative to the root, with `/`. */
  path: string;
  pinned: boolean;
}

/**
 * The file tree of a root (#1425, ADR 0023), shared by its hosts: children load on expand, listings
 * follow the disk, files carry their git status and folders a roll-up mark, ignored files show
 * dimmed on request, and a filter narrows the loaded names. It opens nothing itself: it reports the
 * picked file in `opened`.
 */
@Component({
  selector: "app-file-tree",
  imports: [
    HxButton,
    HxField,
    HxInput,
    HxMessage,
    HxTooltip,
    HxTree,
    HxTreeNodeTemplate,
    LoadingRows,
  ],
  templateUrl: "./file-tree.html",
  styleUrl: "./file-tree.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class FileTree {
  private readonly bridge = inject(TauriBridge);
  private readonly states = inject(FileTreeStates);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);

  protected readonly rootDir = signal("");
  private readonly key = signal("");
  private readonly revision = signal("");

  /** The directory shown. Decorator inputs: the specs run without the compiler transform. */
  @Input({ required: true }) set root(value: string) {
    this.rootDir.set(value);
  }
  /** What the expanded folders, selection and filter are remembered under. */
  @Input({ required: true }) set stateKey(value: string) {
    this.key.set(value);
  }
  /** Changes when the host knows of a git change that touched no shown file, such as a commit. */
  @Input() set gitState(value: string) {
    this.revision.set(value);
  }
  @Output() readonly opened = new EventEmitter<OpenedFile>();

  @ViewChild(HxTree) private tree?: HxTree;

  /** Names this tree: a new one starts with its own expanded folders. */
  protected readonly treeKey = computed(() => JSON.stringify([this.key(), this.rootDir()]));
  protected readonly view = computed(() => this.states.view(this.treeKey()));
  private readonly git = new GitStatus(this.bridge);
  private readonly listings = new DirListings(
    this.bridge,
    () => void this.git.refresh(this.rootDir()),
  );
  /** The listing of the root itself; `undefined` until it arrived. */
  protected readonly rootListing = computed(() => this.listings.dirs().get(""));
  protected readonly error = computed(() => {
    const listing = this.rootListing();
    return listing && "error" in listing ? listing.error : null;
  });
  protected readonly nodes = computed(() => {
    const view = this.view();
    return treeNodes({
      listings: this.listings.dirs(),
      expanded: view.expanded(),
      showIgnored: view.showIgnored(),
      query: view.query(),
      limits: view.limits(),
      marks: this.git.marks(this.rootDir()),
    });
  });
  protected readonly letter = (status: FileStatus) =>
    status === "conflicted" ? "!" : statusLetter(status);

  constructor() {
    effect(() => {
      const root = this.rootDir();
      const view = this.view();
      const wanted = wantedDirs(this.listings.dirs(), view.expanded(), view.showIgnored());
      untracked(() => {
        if (root) this.listings.sync(root, wanted);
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
    this.view().setExpanded(event.node.key, open);
  }

  protected select(selection: unknown): void {
    if (typeof selection === "string") this.view().selected.set(selection);
  }

  /** A click on a row: a file opens, a folder opens or closes, "Show more" shows more. */
  protected activate(node: HxTreeNode, pinned = false): void {
    const data = node.data as RowData;
    if (data.type === "more") {
      this.view().limits.update((limits) =>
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
    this.view().selected.set(node.key);
    this.activate(node, event.ctrlKey || event.metaKey);
  }

  protected setQuery(event: Event): void {
    this.view().query.set((event.target as HTMLInputElement).value);
  }

  /** Escape in the filter field clears it. */
  protected filterKey(event: KeyboardEvent): void {
    if (event.key !== "Escape" || this.view().query() === "") return;
    event.stopPropagation();
    this.view().query.set("");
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
