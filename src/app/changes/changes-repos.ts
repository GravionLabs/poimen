import { ChangeDetectionStrategy, Component, Input, computed, inject, signal } from "@angular/core";
import { HxButton, HxTooltip } from "@gravionlabs/helix-ui";
import { multiRepos, type SpaceRepo } from "../core/space-repos";
import { SpacesStore } from "../core/spaces-store";
import { ChangesView } from "./changes-view";
import { CreatePullRequests } from "./pull-requests";
import { PullRequestsDialog } from "./pull-requests-dialog";

/**
 * The Changes tab of a directory (#1439). A multi-repo space (its directory is the task folder, ADR
 * 0029) gets one section per repository, each the Changes view of that worktree, with a refresh for
 * all and "Create pull requests". Any other directory shows the one view as before.
 */
@Component({
  selector: "app-changes-repos",
  imports: [ChangesView, HxButton, HxTooltip, PullRequestsDialog],
  providers: [CreatePullRequests],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./changes-repos.html",
  styles: `
    :host {
      flex: 1;
      display: flex;
      flex-direction: column;
      min-height: 0;
      min-width: 0;
      font-size: var(--h-font-size-xs);
      color: var(--h-text-color);
    }
    .plain {
      flex: 1;
      display: flex;
      flex-direction: column;
      min-height: 0;
    }
    .task {
      display: flex;
      align-items: center;
      gap: var(--h-space-3);
      padding: var(--h-space-2) var(--h-space-3);
      border-bottom: 1px solid var(--h-content-border-color);
    }
    .spacer {
      flex: 1;
    }
    .count,
    .branch {
      color: var(--h-text-muted-color);
    }
    .branch {
      font-family: var(--font-mono);
    }
    .repos {
      flex: 1;
      min-height: 0;
      overflow: auto;
      display: flex;
      flex-direction: column;
    }
    .repo {
      display: flex;
      flex-direction: column;
      border-bottom: 1px solid var(--h-content-border-color);
    }
    .repo.open {
      flex: 1 0 320px;
    }
    .repo-head {
      display: flex;
      align-items: center;
      gap: var(--h-space-2);
      padding: var(--h-space-1) var(--h-space-3);
      background: var(--h-content-background);
      font-weight: 600;
    }
    .repo-body {
      flex: 1;
      display: flex;
      min-height: 0;
    }
  `,
})
export class ChangesRepos {
  private readonly store = inject(SpacesStore);
  protected readonly pulls = inject(CreatePullRequests);

  protected readonly path = signal("");
  /** A decorator input (the specs run without Angular's compiler transform), like `ChangesView.dir`. */
  @Input({ required: true }) set dir(dir: string) {
    this.path.set(dir);
    this.pulls.dir.set(dir);
  }

  /** The repositories of the space of this directory; `undefined`: an ordinary one. */
  protected readonly repos = computed<readonly SpaceRepo[] | undefined>(() =>
    multiRepos(this.store.spaces().find((s) => s.workspace.cwd === this.path())?.workspace),
  );

  /** Bumped by "Refresh all"; each section reads again on a new value. */
  protected readonly refreshToken = signal(0);
  protected readonly collapsed = signal<ReadonlySet<string>>(new Set());

  protected refreshAll(): void {
    this.refreshToken.update((n) => n + 1);
  }

  protected toggle(path: string): void {
    const next = new Set(this.collapsed());
    if (!next.delete(path)) next.add(path);
    this.collapsed.set(next);
  }
}
