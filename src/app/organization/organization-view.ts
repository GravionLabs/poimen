import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  Input,
  OnInit,
  computed,
  inject,
  signal,
} from "@angular/core";
import { HxButton, HxMessage, HxTag } from "@gravionlabs/helix-ui";
import { orgRoot } from "../core/org-tab";
import { SettingsStore } from "../core/settings";
import { SpaceActions } from "../core/space-actions";
import { SOURCE_PROVIDERS, rootAt } from "../core/source-roots-model";
import { TauriBridge } from "../core/tauri";
import type { RepoInfo } from "../core/repo-info";
import type { RepoResult, SyncSummary } from "../explorer/git-sync";
import type { RepoCloneResult, RepoListResult, RepoListItem } from "../explorer/repo-list-model";
import { resultFor, resultText, stateText, type FetchProgress } from "./organization-model";

/**
 * The organization view of a source root (#1719): its repositories with the git state of each
 * clone, Clone for the missing ones and "Fetch all" with one result per repository. The server
 * lists and clones (`repo.list`, `repo.clone`); `git_fetch_all` fetches.
 */
@Component({
  selector: "app-organization-view",
  imports: [HxButton, HxMessage, HxTag],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./organization-view.html",
  styles: `
    :host {
      display: flex;
      flex-direction: column;
      flex: 1;
      min-height: 0;
      overflow-y: auto;
      padding: var(--h-space-3);
      gap: var(--h-space-3);
    }
    .head {
      display: flex;
      align-items: center;
      gap: var(--h-space-2);
    }
    .head .spacer {
      flex: 1;
    }
    .repos {
      margin: 0;
      padding: 0;
      list-style: none;
    }
    .repos li {
      display: flex;
      gap: var(--h-space-2);
      align-items: center;
      padding: var(--h-space-1) 0;
      border-bottom: 1px solid var(--h-content-border-color);
    }
    .repos .name {
      flex: 1;
      min-width: 0;
      overflow-wrap: anywhere;
    }
  `,
})
export class OrganizationView implements OnInit {
  private readonly bridge = inject(TauriBridge);
  private readonly actions = inject(SpaceActions);
  private readonly settings = inject(SettingsStore);
  private readonly destroyRef = inject(DestroyRef);

  protected readonly rootPath = signal("");
  /** A decorator input (the specs run without Angular's compiler transform). */
  @Input({ required: true }) set tab(id: string) {
    this.rootPath.set(orgRoot(id) ?? "");
  }

  protected readonly root = computed(() => {
    const s = this.settings.settings();
    return rootAt(this.rootPath(), s.sourceRoots, s.home);
  });
  protected readonly provider = computed(
    () => SOURCE_PROVIDERS.find((p) => p.value === this.root()?.provider)?.label ?? "",
  );
  protected readonly folder = computed(
    () => this.rootPath().split(/[\\/]/).filter(Boolean).pop() ?? this.rootPath(),
  );

  protected readonly listing = signal<RepoListResult | null>(null);
  protected readonly loading = signal(true);
  protected readonly failed = signal<string | null>(null);
  /** Git state of the clones by clone path. */
  protected readonly infos = signal<ReadonlyMap<string, RepoInfo>>(new Map());
  protected readonly cloning = signal<ReadonlySet<string>>(new Set());
  protected readonly cloneErrors = signal<ReadonlyMap<string, string>>(new Map());
  protected readonly fetching = signal(false);
  protected readonly progress = signal<FetchProgress | null>(null);
  protected readonly results = signal<readonly RepoResult[]>([]);
  protected readonly fetchError = signal<string | null>(null);

  ngOnInit(): void {
    void this.load();
    const listening = this.bridge.listen<FetchProgress>("git-sync-progress", (p) => {
      if (this.fetching()) this.progress.set(p);
    });
    this.destroyRef.onDestroy(() => void listening.then((unlisten) => unlisten()));
  }

  protected async load(): Promise<void> {
    this.loading.set(true);
    this.failed.set(null);
    try {
      const listing = await this.bridge.invoke<RepoListResult>("repo_list", {
        path: this.rootPath(),
      });
      this.listing.set(listing);
      await this.readStates(listing.repos);
    } catch (err) {
      this.failed.set(String(err));
    } finally {
      this.loading.set(false);
    }
  }

  /** Reads branch, dirty and ahead/behind of every clone; a failure keeps the previous values. */
  private async readStates(repos: readonly RepoListItem[]): Promise<void> {
    const dirs = repos.flatMap((r) => (r.cloned_path ? [r.cloned_path] : []));
    if (dirs.length === 0) return;
    try {
      const found = await this.bridge.invoke<Record<string, RepoInfo> | undefined>("repo_info", {
        dirs,
      });
      this.infos.set(new Map(Object.entries(found ?? {})));
    } catch {
      // the rows stay without a state
    }
  }

  protected state(repo: RepoListItem): string {
    return repo.cloned_path ? stateText(this.infos().get(repo.cloned_path)) : "";
  }

  protected dirty(repo: RepoListItem): number {
    return (repo.cloned_path ? this.infos().get(repo.cloned_path)?.dirty : 0) || 0;
  }

  protected result(repo: RepoListItem): string {
    const found = resultFor(repo, this.results());
    return found ? resultText(found) : "";
  }

  protected resultFailed(repo: RepoListItem): boolean {
    return resultFor(repo, this.results())?.state === "failed";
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
      await this.bridge.invoke<RepoCloneResult>("repo_clone", {
        path: this.rootPath(),
        name: repo.name,
      });
      await this.load();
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

  protected async fetchAll(): Promise<void> {
    if (this.fetching()) return;
    this.fetching.set(true);
    this.fetchError.set(null);
    this.results.set([]);
    this.progress.set(null);
    try {
      const summary = await this.bridge.invoke<SyncSummary>("git_fetch_all", {
        dir: this.rootPath(),
      });
      this.results.set(summary.results);
      await this.readStates(this.listing()?.repos ?? []);
    } catch (err) {
      this.fetchError.set(`Fetch all failed: ${String(err)}`);
    } finally {
      this.fetching.set(false);
      this.progress.set(null);
    }
  }

  protected open(repo: RepoListItem): void {
    if (repo.cloned_path) void this.actions.create(repo.cloned_path, "");
  }
}
