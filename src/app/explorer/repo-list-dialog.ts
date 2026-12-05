import {
  ChangeDetectionStrategy,
  Component,
  EventEmitter,
  Input,
  OnInit,
  Output,
  computed,
  inject,
  signal,
} from "@angular/core";
import { HxButton, HxField, HxInput, HxMessage, HxTag } from "@gravionlabs/helix-ui";
import { SpaceActions } from "../core/space-actions";
import type { SourceRoot } from "../core/source-roots-model";
import { TauriBridge } from "../core/tauri";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import {
  filterRepos,
  type RepoCloneResult,
  type RepoListItem,
  type RepoListResult,
} from "./repo-list-model";

/**
 * "Repositories" of a source root in the explorer (#1717, ADR 0030): the organization's
 * repositories, which of them are cloned below the root, and a Clone action per missing one. The
 * server lists and clones (`repo.list`, `repo.clone`); a clone opens its directory as a space.
 */
@Component({
  selector: "app-repo-list-dialog",
  imports: [DialogShell, HxButton, HxField, HxInput, HxMessage, HxTag],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./repo-list-dialog.html",
  styles: `
    .repos {
      margin: 0 0 var(--h-space-3);
      padding: 0;
      list-style: none;
      max-height: 50vh;
      overflow-y: auto;
    }
    .repos li {
      display: flex;
      gap: var(--h-space-2);
      align-items: center;
      padding: calc(var(--h-space-1) * 0.5) 0;
    }
    .repos .name {
      flex: 1;
      min-width: 0;
      overflow-wrap: anywhere;
    }
  `,
})
export class RepoListDialog implements OnInit {
  private readonly bridge = inject(TauriBridge);
  private readonly actions = inject(SpaceActions);

  @Input({ required: true }) root!: SourceRoot;
  @Output() readonly closed = new EventEmitter<void>();

  protected readonly listing = signal<RepoListResult | null>(null);
  protected readonly loading = signal(true);
  protected readonly failed = signal<string | null>(null);
  protected readonly query = signal("");
  /** The names being cloned. */
  protected readonly cloning = signal<ReadonlySet<string>>(new Set());
  /** Why the last clone failed, by repository name. */
  protected readonly cloneErrors = signal<ReadonlyMap<string, string>>(new Map());

  protected readonly shown = computed(() => filterRepos(this.listing()?.repos ?? [], this.query()));

  ngOnInit(): void {
    void this.load();
  }

  protected setQuery(event: Event): void {
    this.query.set((event.target as HTMLInputElement).value);
  }

  protected async load(): Promise<void> {
    this.loading.set(true);
    this.failed.set(null);
    try {
      this.listing.set(
        await this.bridge.invoke<RepoListResult>("repo_list", {
          path: this.root.path,
        }),
      );
    } catch (err) {
      this.failed.set(String(err));
    } finally {
      this.loading.set(false);
    }
  }

  /** The folder is shown before the clone when it is not the name. */
  protected renamed(repo: RepoListItem): boolean {
    return repo.folder !== repo.name;
  }

  protected async clone(repo: RepoListItem): Promise<void> {
    if (this.cloning().has(repo.name)) return;
    this.cloning.update((s) => new Set(s).add(repo.name));
    this.cloneErrors.update((m) => {
      const next = new Map(m);
      next.delete(repo.name);
      return next;
    });
    try {
      const done = await this.bridge.invoke<RepoCloneResult>("repo_clone", {
        path: this.root.path,
        name: repo.name,
      });
      await this.load();
      void this.actions.create(done.path, "");
    } catch (err) {
      this.cloneErrors.update((m) => new Map(m).set(repo.name, String(err)));
    } finally {
      this.cloning.update((s) => {
        const next = new Set(s);
        next.delete(repo.name);
        return next;
      });
    }
  }

  protected open(repo: RepoListItem): void {
    if (repo.cloned_path) void this.actions.create(repo.cloned_path, "");
  }
}
