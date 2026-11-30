import { Injectable, signal } from "@angular/core";

/** What one file tree remembers while the app runs. */
export class TreeView {
  /** Expanded directories, relative to the root. */
  readonly expanded = signal<ReadonlySet<string>>(new Set());
  readonly selected = signal<string | null>(null);
  readonly query = signal("");
  readonly showIgnored = signal(false);
  /** Entries shown per directory once "Show more" was used. */
  readonly limits = signal<ReadonlyMap<string, number>>(new Map());

  setExpanded(dir: string, open: boolean): void {
    this.expanded.update((dirs) => {
      const next = new Set(dirs);
      if (open) next.add(dir);
      else next.delete(dir);
      return next;
    });
  }
}

/** The state of the file trees by the key their host gives them; nothing is stored on disk. */
@Injectable({ providedIn: "root" })
export class FileTreeStates {
  private readonly views = new Map<string, TreeView>();

  view(key: string): TreeView {
    let view = this.views.get(key);
    if (!view) this.views.set(key, (view = new TreeView()));
    return view;
  }
}
