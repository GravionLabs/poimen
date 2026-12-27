import { Injectable, computed, inject, signal } from "@angular/core";
import { EditorTabs } from "../core/editor-tabs";
import { TauriBridge } from "../core/tauri";
import { UiState } from "../core/ui-state";
import { GithubPulls } from "../github/pulls";
import { Changes } from "./changes";
import { generationId } from "./generation-id";
import { PrBases } from "./pr-base";

/** Where the pull request lives, by the repository's `origin` (#1001). */
export type PullProvider = "github" | "azure-devops";

/** `PullState` of `src-tauri/src/pull_request.rs`. */
export interface PullState {
  /** Missing means GitHub. */
  provider?: PullProvider;
  branch: string | null;
  base: string | null;
  pushed: boolean;
  existing: { number: number; url: string; base?: string | null } | null;
  /** Head branches of the other open pull requests: what this branch can be stacked on (#1341). */
  stackBases?: StackBase[];
  /** The base of this branch's open pull request. */
  prBase?: string | null;
  /** Azure DevOps: the lookup failed (no `az`, extension or login); the text names the fix. */
  error?: string | null;
}

/** `StackBase` of `pull_request.rs`: the head branch of an open pull request. */
export interface StackBase {
  number: number;
  branch: string;
}

interface Draft {
  title: string;
  body: string;
}

interface Created {
  number: number;
  url: string;
}

/** The dialog of "Create pull request..." (#996): its fields and what is running. */
export interface PullDialog {
  base: string;
  title: string;
  body: string;
  draft: boolean;
  /** An agent drafts title and body. */
  drafting: boolean;
  /** `gh pr create` runs. */
  creating: boolean;
  /** The error of the last draft or create; the fields stay as they are. */
  error: string | null;
  /** "Stack on #N" choices of the base field (#1341). */
  stackBases: StackBase[];
  /** The provider of the repository: what happens after the creation depends on it. */
  provider: PullProvider;
}

/**
 * Creating a pull request for the branch of the directory of a Changes tab: the state that decides
 * whether the button shows (branch pushed, no open pull request), the dialog and its two backend
 * calls. Provided per Changes tab. Never pushes; a failure keeps every field.
 */
@Injectable()
export class CreatePullRequest {
  private readonly bridge = inject(TauriBridge);
  private readonly changes = inject(Changes);
  private readonly tabs = inject(EditorTabs);
  private readonly ui = inject(UiState);
  private readonly pulls = inject(GithubPulls);
  private readonly prBases = inject(PrBases);

  readonly state = signal<PullState | null>(null);
  readonly dialog = signal<PullDialog | null>(null);
  private run = 0;
  private currentDraft: string | null = null;

  /** The branch is pushed, has no open pull request and is not the base itself. */
  readonly canCreate = computed(() => {
    const s = this.state();
    return !!s && !!s.branch && !!s.base && s.pushed && !s.existing && s.branch !== s.base;
  });

  /**
   * Reads the state again; a failure (no `gh`, offline) hides the button. An Azure DevOps state
   * with an error keeps the button, so the dialog can show the error and its fix.
   */
  async load(): Promise<void> {
    const dir = this.changes.dir();
    if (!dir) return;
    const run = ++this.run;
    try {
      const state = await this.prBases.read(dir);
      if (run !== this.run) return;
      this.state.set(state);
      this.usePrBase(state.prBase ?? null);
    } catch {
      if (run === this.run) this.state.set(null);
    }
  }

  /** The Changes diff compares against the pull request's base; a change reads the list again. */
  private usePrBase(base: string | null): void {
    if (this.changes.prBase() === base) return;
    this.changes.prBase.set(base);
    void this.changes.refresh();
  }

  open(): void {
    const s = this.state();
    if (!s || !this.canCreate()) return;
    this.dialog.set({
      base: s.base ?? "",
      title: "",
      body: "",
      draft: false,
      drafting: false,
      creating: false,
      error: s.error ?? null,
      stackBases: s.stackBases ?? [],
      provider: s.provider ?? "github",
    });
  }

  patch(change: Partial<PullDialog>): void {
    this.dialog.update((d) => (d ? { ...d, ...change } : d));
  }

  /** Closes the dialog; a running draft is stopped. */
  close(): void {
    void this.cancelDraft();
    this.dialog.set(null);
  }

  /** The harness for "Draft with agent" (the one of the commit message); none hides the button. */
  readonly harness = this.changes.messageHarness;

  /** Fills title and body from the commits and the diff; an error leaves the fields as they were. */
  async draftWithAgent(): Promise<void> {
    const d = this.dialog();
    const harness = this.harness();
    if (!d || !harness || d.drafting || d.creating) return;
    const id = generationId("pull-request");
    this.currentDraft = id;
    this.patch({ drafting: true, error: null });
    try {
      const draft = await this.bridge.invoke<Draft>("changes_draft_pull_request", {
        dir: this.changes.dir(),
        harness,
        base: d.base,
        id,
      });
      if (this.currentDraft !== id) return;
      this.patch({ title: draft.title, body: draft.body });
    } catch (error) {
      if (this.currentDraft === id) this.patch({ error: String(error) });
    } finally {
      if (this.currentDraft === id) {
        this.currentDraft = null;
        this.patch({ drafting: false });
      }
    }
  }

  async cancelDraft(): Promise<void> {
    const id = this.currentDraft;
    if (!id) return;
    this.currentDraft = null;
    this.patch({ drafting: false });
    try {
      await this.bridge.invoke("changes_generate_cancel", { id });
    } catch {
      // The call ends by its own deadline.
    }
  }

  /** Creates the pull request and opens its detail; an error stays in the dialog, nothing is lost. */
  async create(): Promise<void> {
    const d = this.dialog();
    if (!d || d.creating || d.drafting || !d.title.trim() || !d.base.trim()) return;
    this.patch({ creating: true, error: null });
    try {
      const created = await this.bridge.invoke<Created>("changes_create_pull_request", {
        dir: this.changes.dir(),
        base: d.base.trim(),
        title: d.title.trim(),
        body: d.body,
        draft: d.draft,
      });
      this.dialog.set(null);
      void this.load();
      // The GitHub tab knows GitHub pull requests only; an Azure DevOps one shows in the sidebar chip.
      if (d.provider === "github") await this.showDetail(created);
    } catch (error) {
      this.patch({ creating: false, error: String(error) });
    }
  }

  private async showDetail(created: Created): Promise<void> {
    this.ui.selectGithubPage("pulls");
    this.tabs.openGithub();
    await this.pulls.load(true);
    const row = this.pulls.rows().find((r) => r.url === created.url);
    if (row) await this.pulls.openDetail(row);
  }
}
