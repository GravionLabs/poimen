import { Injectable, effect, inject, untracked } from "@angular/core";
import { CloudRuns, type CloudRepo, type CloudRun } from "../deliver/cloud-runs";
import { NotificationCenter, type CloudNews } from "./notification-center";
import { Sounds } from "./sounds";

/**
 * What the runs of `repos` tell since the last look: a run that was seen unfinished failed, or
 * finished and created a pull request. A run first seen finished is not news, and `reported`
 * (`<repo key>#<run id>`) names a run once. The created items of a run are read after its end, so a
 * finished run without them stays `pending`. `next` is what to remember.
 */
export function cloudNews(
  pending: ReadonlySet<string>,
  reported: ReadonlySet<string>,
  repos: readonly CloudRepo[],
): { next: Set<string>; news: (CloudNews & { key: string })[] } {
  // A failed read leaves a run out; what was seen of it stays.
  const next = new Set(pending);
  const news: (CloudNews & { key: string })[] = [];
  for (const repo of repos) {
    for (const run of repo.runs) {
      const key = `${repo.key}#${run.id}`;
      if (run.state === "queued" || run.state === "running") {
        next.add(key);
        continue;
      }
      if (!next.has(key)) continue;
      const found = reported.has(key) ? undefined : newsOf(repo, run);
      if (found) news.push({ key, ...found });
      const awaitsDetail = !found && run.detail === null && run.state !== "skipped";
      if (!awaitsDetail) next.delete(key);
    }
  }
  return { next, news };
}

function newsOf(repo: CloudRepo, run: CloudRun): CloudNews | undefined {
  const base = { workflow: run.workflow, repository: repo.name };
  if (run.state === "failure") return { ...base, failed: true, url: run.url, number: null };
  const pull = run.detail?.created.find((item) => item.kind === "create_pull_request");
  return pull ? { ...base, failed: false, url: pull.url, number: pull.number } : undefined;
}

/**
 * Tells the user when a cloud run fails or opens a pull request, as for checks (#995): one
 * notification center entry each and the sound. It reads nothing itself, only what `CloudRuns` holds.
 */
@Injectable({ providedIn: "root" })
export class CloudRunWatch {
  private readonly runs = inject(CloudRuns);
  private readonly center = inject(NotificationCenter);
  private readonly sounds = inject(Sounds);
  private pending: ReadonlySet<string> = new Set();
  private readonly reported = new Set<string>();

  constructor() {
    effect(() => {
      const repos = this.runs.repos();
      untracked(() => this.observe(repos));
    });
  }

  /** Compares the runs with the last look and records the news. */
  observe(repos: readonly CloudRepo[], now: number = Date.now()): void {
    const { next, news } = cloudNews(this.pending, this.reported, repos);
    this.pending = next;
    if (news.length === 0) return;
    for (const { key } of news) this.reported.add(key);
    this.center.recordCloudRuns(news, now);
    // A failure asks for the user like a block: it plays the blocked sound.
    this.sounds.notifyResult(news.some((n) => n.failed) ? "blocked" : "done", now);
  }
}
