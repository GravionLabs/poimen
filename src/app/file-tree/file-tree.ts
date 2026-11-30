import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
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
import { HxButton, HxMessage, HxTree, HxTreeNodeTemplate } from "@gravionlabs/helix-ui";
import type { HxTreeNode, HxTreeNodeEvent } from "@gravionlabs/helix-ui";
import { joinPath } from "../core/path";
import { TauriBridge } from "../core/tauri";
import { LoadingRows } from "../ui/loading/loading-rows";
import { watchDir, type FsChanged, type FsEntry } from "./file-watch";

/** `path` below `root` as `fs_list` and `fs_watch` take it; `""` is the root. */
export function relativeDir(root: string, path: string): string {
  return path === root ? "" : path.slice(root.replace(/[\\/]+$/, "").length + 1);
}

/** The nodes of the listed entries of `dir`; the keys are absolute paths. */
export function fileNodes(
  dir: string,
  listed: ReadonlyMap<string, readonly FsEntry[]>,
  expanded: ReadonlySet<string>,
): HxTreeNode<FsEntry>[] {
  return (listed.get(dir) ?? []).map((entry) => {
    const key = joinPath(dir, entry.name);
    const folder = entry.kind === "dir";
    return {
      key,
      label: entry.name,
      leaf: !folder,
      expanded: folder && expanded.has(key),
      children: folder ? fileNodes(key, listed, expanded) : undefined,
      data: entry,
    };
  });
}

/**
 * The files below a root over `fs_list` and `fs_watch` (ADR 0023: the one tree of the pane editor
 * and the space panel). A folder is listed and watched while it is expanded. A click or Enter on a
 * file reports `opened`, a double click `pinned`; opening is the host's.
 */
@Component({
  selector: "app-file-tree",
  imports: [HxButton, HxMessage, HxTree, HxTreeNodeTemplate, LoadingRows],
  templateUrl: "./file-tree.html",
  styleUrl: "./file-tree.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class FileTree {
  private readonly bridge = inject(TauriBridge);

  // Decorator inputs: the specs run without Angular's compiler transform.
  private readonly rootDir = signal("");
  protected readonly openDirs = signal<ReadonlySet<string>>(new Set());
  protected readonly current = signal<string | null>(null);
  /** The absolute path the tree starts from. */
  @Input({ required: true }) set root(value: string) {
    this.rootDir.set(value);
  }
  /** The expanded folders (absolute paths); `expandedChange` reports what the user changes. */
  @Input() set expanded(value: ReadonlySet<string>) {
    this.openDirs.set(value);
  }
  /** The file the host shows. */
  @Input() set selected(value: string | null) {
    this.current.set(value);
  }
  @Output() readonly expandedChange = new EventEmitter<ReadonlySet<string>>();
  @Output() readonly opened = new EventEmitter<string>();
  @Output() readonly pinned = new EventEmitter<string>();

  @ViewChild(HxTree) private readonly tree?: HxTree;

  private readonly listed = signal<ReadonlyMap<string, readonly FsEntry[]>>(new Map());
  /** Why the root cannot be listed. */
  protected readonly error = signal<string | null>(null);
  protected readonly loading = computed(
    () => !this.listed().has(this.rootDir()) && this.error() === null,
  );
  protected readonly nodes = computed(() =>
    fileNodes(this.rootDir(), this.listed(), this.openDirs()),
  );
  protected readonly empty = computed(
    () => this.listed().get(this.rootDir())?.length === 0 && this.error() === null,
  );

  /** The running watches by folder. */
  private readonly watches = new Map<string, () => void>();
  /** The latest listing asked for per folder; an older answer is dropped. */
  private readonly asked = new Map<string, number>();
  private sequence = 0;

  constructor() {
    effect(() => {
      const root = this.rootDir();
      if (!root) return;
      untracked(() => {
        this.reset();
        void this.open(root);
      });
    });
    let unlisten: (() => void) | undefined;
    let destroyed = false;
    void this.bridge
      .listen<FsChanged>("fs-changed", (event) => {
        const root = this.rootDir();
        if (event.root !== root) return;
        const dir = [...this.watches.keys()].find((d) => relativeDir(root, d) === event.dir);
        if (dir !== undefined) void this.list(dir);
      })
      .then((stop) => (destroyed ? stop() : (unlisten = stop)));
    inject(DestroyRef).onDestroy(() => {
      destroyed = true;
      unlisten?.();
      this.reset();
    });
  }

  private reset(): void {
    this.watches.forEach((stop) => stop());
    this.watches.clear();
    this.asked.clear();
    this.listed.set(new Map());
    this.error.set(null);
  }

  /** Watches `dir`, then lists it, so no change in between is missed. */
  private async open(dir: string): Promise<void> {
    if (this.watches.has(dir)) return;
    const root = this.rootDir();
    const watch = watchDir(this.bridge, root, relativeDir(root, dir));
    this.watches.set(dir, watch.stop);
    await watch.ready;
    if (this.watches.get(dir) === watch.stop) await this.list(dir);
  }

  private async list(dir: string): Promise<void> {
    const root = this.rootDir();
    const turn = ++this.sequence;
    this.asked.set(dir, turn);
    const current = () => this.asked.get(dir) === turn;
    try {
      const entries = await this.bridge.invoke<FsEntry[]>("fs_list", {
        root,
        dir: relativeDir(root, dir),
        hidden: true,
      });
      if (!current()) return;
      if (dir === root) this.error.set(null);
      this.listed.update((m) => new Map(m).set(dir, entries));
      this.dropGone(dir, entries);
      // The expanded folders in it follow, also those remembered from an earlier view.
      for (const entry of entries) {
        const child = joinPath(dir, entry.name);
        if (entry.kind === "dir" && this.openDirs().has(child)) void this.open(child);
      }
    } catch (e) {
      if (!current()) return;
      if (dir === root) this.error.set(e instanceof Error ? e.message : String(e));
      this.listed.update((m) => new Map(m).set(dir, []));
    }
  }

  /** Ends the watches below `dir` of folders that are no longer in it. */
  private dropGone(dir: string, entries: readonly FsEntry[]): void {
    const kept = entries.filter((e) => e.kind === "dir").map((e) => joinPath(dir, e.name));
    const below = `${dir.replace(/[\\/]+$/, "")}/`;
    const gone = (path: string) =>
      path !== dir &&
      path.startsWith(below) &&
      !kept.some((k) => path === k || path.startsWith(`${k}/`));
    for (const [path, stop] of this.watches) {
      if (!gone(path)) continue;
      stop();
      this.watches.delete(path);
      this.asked.delete(path);
    }
    this.listed.update((m) => new Map([...m].filter(([path]) => !gone(path))));
  }

  protected retry(): void {
    const root = this.rootDir();
    this.reset();
    void this.open(root);
  }

  protected onExpand(event: HxTreeNodeEvent): void {
    const dir = event.node.key;
    this.change((open) => open.add(dir));
    void this.open(dir);
  }

  protected onCollapse(event: HxTreeNodeEvent): void {
    const dir = event.node.key;
    this.change((open) => open.delete(dir));
    this.watches.get(dir)?.();
    this.watches.delete(dir);
    this.asked.delete(dir);
  }

  private change(apply: (open: Set<string>) => void): void {
    const next = new Set(this.openDirs());
    apply(next);
    this.openDirs.set(next);
    this.expandedChange.emit(next);
  }

  /** The node of the row an event happened in; the tree puts its key on the tree item. */
  private nodeOf(event: Event): HxTreeNode<FsEntry> | undefined {
    const key = (event.target as HTMLElement).closest("[role=treeitem]")?.getAttribute("data-key");
    const find = (nodes: readonly HxTreeNode<FsEntry>[]): HxTreeNode<FsEntry> | undefined => {
      for (const node of nodes) {
        if (node.key === key) return node;
        const below = find(node.children ?? []);
        if (below) return below;
      }
      return undefined;
    };
    return key ? find(this.nodes()) : undefined;
  }

  @HostListener("click", ["$event"])
  protected onClick(event: Event): void {
    if (!(event.target as HTMLElement).closest(".hx-tree-node-content")) return;
    this.activate(this.nodeOf(event));
  }

  @HostListener("keydown", ["$event"])
  protected onKey(event: KeyboardEvent): void {
    if (event.key === "Enter" || event.key === " ") this.activate(this.nodeOf(event));
  }

  @HostListener("dblclick", ["$event"])
  protected onDoubleClick(event: Event): void {
    const node = this.nodeOf(event);
    if (node?.leaf) this.pinned.emit(node.key);
  }

  /** A folder opens or closes, a file is reported. */
  private activate(node: HxTreeNode<FsEntry> | undefined): void {
    if (!node) return;
    if (node.leaf) this.opened.emit(node.key);
    else this.tree?.toggle(node.key);
  }
}
