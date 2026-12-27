import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  computed,
  effect,
  inject,
  signal,
  untracked,
} from "@angular/core";
import { HxButton, HxList, HxListRow, HxMessage, HxTooltip } from "@gravionlabs/helix-ui";
import { splitPath } from "../changes/change-sections";
import {
  agentDoneWithin,
  statusLetter,
  type ChangeList,
  type ChangedFile,
} from "../changes/changes";
import { PrBases, baseArgs } from "../changes/pr-base";
import { Attention } from "../core/attention";
import { EditorTabs } from "../core/editor-tabs";
import { ExternalEditor, joinPath } from "../core/external-editor";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { ContextMenu } from "../ui/context-menu/context-menu";
import { plainGroups, type MenuGroup } from "../ui/context-menu/menu-model";
import { LoadingRows } from "../ui/loading/loading-rows";
import { ActiveSpace } from "./active-space";

/** What was last read, with the directory it belongs to. */
interface Read {
  dir: string;
  /** The repository's top level: the base of every listed path. */
  root: string;
  list: ChangeList | null;
  error: string | null;
}

/** The menu of a changed file; a deleted file is not there to open. */
export function changeMenu(file: ChangedFile): MenuGroup[] {
  const disabled = file.status === "deleted" ? "The file was deleted" : false;
  return plainGroups([
    { id: "preview", label: "Preview", disabled },
    { id: "open-in-editor", label: "Open in external editor", disabled },
  ]);
}

/**
 * The Changes section of the space panel (#1427): the files `changes_list` reports against the base
 * of the branch's pull request, else the base branch, as the Changes tab shows them first. A click
 * opens the file's diff there. Reads when the space or its git state changes, when an agent of the
 * directory turns done and when the window gets the focus; never polls.
 */
@Component({
  selector: "app-space-panel-changes",
  imports: [ContextMenu, HxButton, HxList, HxListRow, HxMessage, HxTooltip, LoadingRows],
  templateUrl: "./changes-section.html",
  styleUrl: "./changes-section.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ChangesSection {
  private readonly bridge = inject(TauriBridge);
  private readonly store = inject(SpacesStore);
  private readonly tabs = inject(EditorTabs);
  private readonly prBases = inject(PrBases);
  private readonly externalEditor = inject(ExternalEditor);
  private readonly space = inject(ActiveSpace).space;

  private readonly dir = computed(() => this.space()?.cwd ?? "");
  /** Changes when the branch, the number of changed files or the upstream distance does. */
  private readonly gitState = computed(() => {
    const id = this.space()?.space_id;
    const repo = this.store.spaces().find((n) => n.workspace.space_id === id)?.repo;
    return JSON.stringify([repo?.branch, repo?.dirty, repo?.ahead, repo?.behind]);
  });

  private readonly read = signal<Read | null>(null);
  /** The read of the shown directory; `null` until it arrived. */
  protected readonly current = computed(() => {
    const read = this.read();
    return read?.dir === this.dir() ? read : null;
  });
  protected readonly menu = signal<{ file: ChangedFile; x: number; y: number } | null>(null);
  protected readonly menuGroups = computed(() => {
    const menu = this.menu();
    return menu ? changeMenu(menu.file) : [];
  });
  protected readonly split = splitPath;
  protected readonly statusLetter = statusLetter;
  private run = 0;

  constructor() {
    effect(() => {
      this.dir();
      this.gitState();
      untracked(() => void this.refresh());
    });
    const attention = inject(Attention);
    effect(() => {
      const changes = attention.lastChanges();
      untracked(() => {
        if (agentDoneWithin(changes, this.store.panes(), this.dir())) void this.refresh();
      });
    });
    if (typeof window !== "undefined") {
      const onFocus = () => void this.refresh();
      window.addEventListener("focus", onFocus);
      inject(DestroyRef).onDestroy(() => window.removeEventListener("focus", onFocus));
    }
  }

  protected async refresh(): Promise<void> {
    const dir = this.dir();
    if (!dir) return;
    const run = ++this.run;
    try {
      const prBase = await this.prBases.of(dir);
      if (run !== this.run) return;
      const [list, root] = await Promise.all([
        this.bridge.invoke<ChangeList>("changes_list", {
          dir,
          scope: "base",
          ...baseArgs(prBase),
        }),
        this.bridge.invoke<string>("repo_root", { dir }),
      ]);
      if (run === this.run) this.read.set({ dir, root: root || dir, list, error: null });
    } catch (error) {
      if (run === this.run) this.read.set({ dir, root: dir, list: null, error: String(error) });
    }
  }

  protected openDiff(file: ChangedFile): void {
    this.tabs.openChanges(this.dir(), file.path);
  }

  protected openMenu(event: MouseEvent, file: ChangedFile): void {
    event.preventDefault();
    this.menu.set({ file, x: event.clientX, y: event.clientY });
  }

  protected pickMenu(id: string, file: ChangedFile): void {
    this.menu.set(null);
    const root = this.current()?.root;
    if (!root) return;
    const path = joinPath(root, file.path);
    if (id === "preview") this.tabs.openPreview(path);
    else void this.externalEditor.open(path);
  }

  protected title(file: ChangedFile): string {
    const name = file.old_path ? `${file.old_path} → ${file.path}` : file.path;
    return `${name} (${file.status})`;
  }
}
