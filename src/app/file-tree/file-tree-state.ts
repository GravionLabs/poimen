import { Injectable, signal, type WritableSignal } from "@angular/core";

/** What one file tree remembers while the app runs. */
export class TreeView {
  /** Expanded directories, relative to the root. */
  readonly expanded = signal<ReadonlySet<string>>(new Set());
  readonly selected = signal<string | null>(null);
  readonly query = signal("");
  readonly showIgnored: WritableSignal<boolean>;
  /** Entries shown per directory once "Show more" was used. */
  readonly limits = signal<ReadonlyMap<string, number>>(new Map());

  constructor(showIgnored = false) {
    this.showIgnored = signal(showIgnored);
  }

  setExpanded(dir: string, open: boolean): void {
    this.expanded.update((dirs) => {
      const next = new Set(dirs);
      if (open) next.add(dir);
      else next.delete(dir);
      return next;
    });
  }
}

/** The state of the space panel's file trees by space and root; nothing is stored on disk. */
@Injectable({ providedIn: "root" })
export class FileTreeStates {
  private readonly views = new Map<string, TreeView>();

  view(key: string): TreeView {
    let view = this.views.get(key);
    if (!view) this.views.set(key, (view = new TreeView()));
    return view;
  }
}
