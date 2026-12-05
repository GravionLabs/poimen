import { Injectable, computed, inject, signal } from "@angular/core";
import { EditorTabs } from "../core/editor-tabs";
import { multiRepos, type SpaceRepo } from "../core/space-repos";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { UiState } from "../core/ui-state";
import { GithubPulls } from "../github/pulls";
import type { PullState } from "./pull-request";

/** A pull request of one repository of the task. */
export interface RepoPull {
  repo: SpaceRepo;
  number: number;
  url: string;
}

/** The repositories a "Create pull requests" run would open a pull request for. */
export interface PullTarget {
  repo: SpaceRepo;
  state: PullState;
}

/** The dialog of "Create pull requests" (#1439): one title and description for every repository. */
export interface PullsDialog {
  title: string;
  body: string;
  draft: boolean;
  /** The repositories that get a pull request. */
  targets: PullTarget[];
  /** The repositories that have one already (they are cross-linked, not touched). */
  existing: RepoPull[];
  /** Created by an earlier try of this dialog; linked again with the rest. */
  made: RepoPull[];
  creating: boolean;
  error: string | null;
}

/** `owner/repo#number` of a pull request. */
export function pullRef(pull: RepoPull): string {
  return `${pull.repo.owner}/${pull.repo.repo}#${pull.number}`;
}

/** The marker line that starts the cross-link block of a body. */
export const RELATED_HEADING = "Related pull requests of this task:";

/** `body` plus a list of `others` (empty list: the body as it is). */
export function crossLinkBody(body: string, others: readonly RepoPull[]): string {
  if (others.length === 0) return body;
  const list = others.map((p) => `- ${pullRef(p)} ${p.url}`).join("\n");
  return `${body.trimEnd()}\n\n---\n${RELATED_HEADING}\n${list}\n`;
}

/**
 * "Create pull requests" of a multi-repo Changes tab (#1439): one pull request per repository whose
 * branch is pushed and has none yet, each body cross-linking the others. Never pushes. A failure
 * stops the run, keeps the fields and links what was created.
 */
@Injectable()
export class CreatePullRequests {
  private readonly bridge = inject(TauriBridge);
  private readonly store = inject(SpacesStore);
  private readonly tabs = inject(EditorTabs);
  private readonly ui = inject(UiState);
  private readonly githubPulls = inject(GithubPulls);

  /** The task folder of the tab. */
  readonly dir = signal("");
  readonly repos = computed<readonly SpaceRepo[]>(() => {
    const dir = this.dir();
    return multiRepos(this.store.spaces().find((s) => s.workspace.cwd === dir)?.workspace) ?? [];
  });
  readonly dialog = signal<PullsDialog | null>(null);
  readonly reading = signal(false);

  /** Reads the state of each repository, then opens the dialog when one needs a pull request. */
  async open(): Promise<void> {
    if (this.reading()) return;
    this.reading.set(true);
    try {
      const read = await Promise.all(
        this.repos().map(async (repo) => {
          try {
            const state = await this.bridge.invoke<PullState>("changes_pr_state", {
              dir: repo.path,
            });
            return { repo, state };
          } catch {
            return { repo, state: null };
          }
        }),
      );
      const targets = read.filter(
        (r): r is PullTarget =>
          !!r.state &&
          !!r.state.branch &&
          !!r.state.base &&
          r.state.pushed &&
          !r.state.existing &&
          r.state.branch !== r.state.base,
      );
      const existing = read.flatMap(({ repo, state }) =>
        state?.existing ? [{ repo, ...state.existing }] : [],
      );
      this.dialog.set({
        title: "",
        body: "",
        draft: false,
        targets,
        existing,
        made: [],
        creating: false,
        error:
          targets.length === 0 ? "No repository has a pushed branch without a pull request." : null,
      });
    } finally {
      this.reading.set(false);
    }
  }

  patch(change: Partial<PullsDialog>): void {
    this.dialog.update((d) => (d ? { ...d, ...change } : d));
  }

  close(): void {
    this.dialog.set(null);
  }

  /** The button shows in a multi-repo tab. */
  readonly available = computed(() => this.repos().length > 1);

  async create(): Promise<void> {
    const d = this.dialog();
    if (!d || d.creating || !d.title.trim() || d.targets.length === 0) return;
    this.patch({ creating: true, error: null });
    const created: RepoPull[] = [];
    let failure: string | null = null;
    for (const { repo, state } of d.targets) {
      try {
        const made = await this.bridge.invoke<{ number: number; url: string }>(
          "changes_create_pull_request",
          {
            dir: repo.path,
            base: state.base ?? "",
            title: d.title.trim(),
            body: d.body,
            draft: d.draft,
          },
        );
        created.push({ repo, ...made });
      } catch (error) {
        failure = `${repo.repo}: ${String(error)}`;
        break;
      }
    }
    const everyMade = [...d.made, ...created];
    const linkFailure = await this.link(d.body, [...everyMade, ...d.existing], everyMade);
    if (failure || linkFailure) {
      // What was created stays; the fields stay so the rest can be tried again.
      const done = created.map(pullRef).join(", ");
      const text = [failure, linkFailure, done && `Created: ${done}`].filter(Boolean).join("\n");
      this.patch({
        creating: false,
        error: text,
        targets: d.targets.filter((t) => !created.some((c) => c.repo.path === t.repo.path)),
        made: everyMade,
      });
      return;
    }
    this.dialog.set(null);
    if (created.length > 0) await this.showDetail(created[0]);
  }

  /** Rewrites the body of each created pull request with the links to all the others. */
  private async link(
    body: string,
    all: readonly RepoPull[],
    created: readonly RepoPull[],
  ): Promise<string | null> {
    const errors: string[] = [];
    for (const pull of created) {
      const others = all.filter((p) => p.url !== pull.url);
      if (others.length === 0) continue;
      try {
        await this.bridge.invoke("changes_update_pull_request_body", {
          dir: pull.repo.path,
          number: pull.number,
          body: crossLinkBody(body, others),
        });
      } catch (error) {
        errors.push(`${pull.repo.repo}: could not link the pull requests: ${String(error)}`);
      }
    }
    return errors.length ? errors.join("\n") : null;
  }

  private async showDetail(created: RepoPull): Promise<void> {
    this.ui.selectGithubPage("pulls");
    this.tabs.openGithub();
    await this.githubPulls.load(true);
    const row = this.githubPulls.rows().find((r) => r.url === created.url);
    if (row) await this.githubPulls.openDetail(row);
  }
}
