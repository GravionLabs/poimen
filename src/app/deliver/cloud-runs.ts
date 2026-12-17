import { DestroyRef, Injectable, computed, effect, inject, signal, untracked } from "@angular/core";
import { SettingsStore } from "../core/settings";
import type { Space } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { formatDuration, formatTokens } from "../core/transcripts";
import type { GhError } from "../github/pulls";

/** A safe output that created something on GitHub (`CreatedItem` of `gh_aw_runs.rs`). */
export interface CreatedItem {
  kind: string;
  url: string;
  number: number | null;
}

export interface RunDetail {
  tokens: number | null;
  /** GitHub's AI credits, the cost gh-aw reports. */
  aiCredits: number | null;
  created: CreatedItem[];
  staged: boolean;
  preview: string | null;
}

export type CloudState =
  | "queued"
  | "running"
  | "success"
  | "failure"
  | "cancelled"
  | "skipped"
  | "other";

export interface CloudRun {
  id: number;
  attempt: number;
  workflow: string;
  engine: string | null;
  event: string;
  actor: string;
  state: CloudState;
  startedAt: string;
  durationSecs: number | null;
  url: string;
  detail: RunDetail | null;
}

export interface CloudRepo {
  key: string;
  name: string;
  root: string;
  runs: CloudRun[];
  error: GhError | null;
}

export interface CloudRunsResult {
  repos: CloudRepo[];
  extensionMissing: boolean;
}

/** The directories of the repositories that have a space on this computer. */
export function cloudDirs(spaces: readonly Space[]): string[] {
  const dirs = spaces.flatMap((s) => [s.cwd, ...(s.repos ?? []).map((r) => r.path)]);
  return [...new Set(dirs.filter((d): d is string => !!d))].sort();
}

/** `12 min 05 s`, running runs counted up to `now`; empty when unknown. */
export function cloudDuration(run: CloudRun, now: number): string {
  if (run.state === "running") {
    const ms = now - Date.parse(run.startedAt);
    return Number.isNaN(ms) ? "" : formatDuration(Math.max(0, ms));
  }
  return run.durationSecs === null ? "" : formatDuration(run.durationSecs * 1000);
}

/** `182k tokens · 4.25 AI credits`, whatever gh-aw reports of the two. */
export function cloudCost(detail: RunDetail): string {
  return [
    detail.tokens === null ? "" : `${formatTokens(detail.tokens)} tokens`,
    detail.aiCredits === null ? "" : `${Math.round(detail.aiCredits * 100) / 100} AI credits`,
  ]
    .filter((t) => t !== "")
    .join(" · ");
}

/** `create issue #12`. */
export function createdLabel(item: CreatedItem): string {
  const kind = item.kind.replace(/_/g, " ");
  return item.number === null ? kind : `${kind} #${item.number}`;
}

/** A failed read keeps the runs that were shown before. */
function merge(previous: readonly CloudRepo[], next: readonly CloudRepo[]): CloudRepo[] {
  return next.map((repo) => {
    const before = repo.error ? previous.find((p) => p.key === repo.key) : undefined;
    return before && repo.runs.length === 0 ? { ...repo, runs: before.runs } : repo;
  });
}

/**
 * The gh-aw runs on GitHub Actions of the repositories with a space (ADR 0038, "Cloud runs"):
 * read every `runs.cloudPollSeconds` while the app runs, and when the set of spaces changes.
 * They are no agent-events runs; `repos` is what the Runs view and later readers show.
 */
@Injectable({ providedIn: "root" })
export class CloudRuns {
  private readonly store = inject(SpacesStore);
  private readonly settings = inject(SettingsStore);
  private readonly bridge = inject(TauriBridge);
  private readonly _repos = signal<readonly CloudRepo[]>([]);
  private readonly _extensionMissing = signal(false);
  readonly repos = this._repos.asReadonly();
  readonly extensionMissing = this._extensionMissing.asReadonly();
  /** The repositories with a run to show, or an error to tell. */
  readonly shown = computed(() => this._repos().filter((r) => r.runs.length > 0 || r.error));
  private readonly dirs = computed(() => cloudDirs(this.store.snapshot().spaces).join("\n"));
  private readonly seconds = computed(() => this.settings.settings().cloudPollSeconds);
  private reading = false;
  private again = false;

  constructor() {
    effect(() => {
      this.dirs();
      untracked(() => void this.poll());
    });
    effect((onCleanup) => {
      const timer = setInterval(() => void this.poll(), this.seconds() * 1000);
      onCleanup(() => clearInterval(timer));
    });
    inject(DestroyRef).onDestroy(() => (this.again = false));
  }

  /** Reads once; a change while reading reads again afterwards. */
  async poll(): Promise<void> {
    if (this.reading) {
      this.again = true;
      return;
    }
    const dirs = this.dirs();
    if (dirs === "") {
      this._repos.set([]);
      return;
    }
    this.reading = true;
    try {
      const found = await this.bridge.invoke<CloudRunsResult | undefined>("github_aw_runs", {
        dirs: dirs.split("\n"),
      });
      if (found) {
        this._repos.set(merge(this._repos(), found.repos));
        this._extensionMissing.set(found.extensionMissing);
      }
    } catch {
      // keep what was read before
    } finally {
      this.reading = false;
    }
    if (this.again) {
      this.again = false;
      // Only a changed set of spaces is worth an early read; the timer covers the rest.
      if (this.dirs() !== dirs) await this.poll();
    }
  }
}
