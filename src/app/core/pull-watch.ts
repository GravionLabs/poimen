import { DestroyRef, Injectable, Injector, computed, inject, signal } from "@angular/core";
import { NotificationCenter, type PullWatchNote } from "./notification-center";
import { SpaceActions } from "./space-actions";
import { SpacesStore } from "./spaces-store";
import { TauriBridge } from "./tauri";

/** How often the watches are read while the server lists one. */
export const PULL_WATCH_POLL_MS = 5000;

export type PullWatchEnd =
  | "closed"
  | "merged"
  | "fork"
  | "not_found"
  | "no_new_commit"
  | "prompt_limit";

/** One watch as `pr_watch.list` answers it (`PrWatchInfo` of `poimen-protocol`). */
export interface PullWatchInfo {
  space_id: string;
  host: string;
  repo: string;
  number: number;
  since_ms: number;
  head?: string;
  ended?: PullWatchEnd;
  error?: string;
  /** The terminal of the agent of the space; absent when it has none. */
  terminal_id?: string;
  prompts: number;
  waiting?: string;
}

export const FORK_REASON = "A pull request from a fork is not watched.";

const ENDED_PREFIX = "The watch ended: ";

const ENDED: Record<PullWatchEnd, string> = {
  closed: `${ENDED_PREFIX}the pull request was closed.`,
  merged: `${ENDED_PREFIX}the pull request was merged.`,
  fork: FORK_REASON,
  not_found: `${ENDED_PREFIX}GitHub does not know this pull request.`,
  no_new_commit: `${ENDED_PREFIX}the agent was prompted several times without a new commit.`,
  prompt_limit: `${ENDED_PREFIX}the limit of prompts for one pull request is reached.`,
};

const sentence = (text: string) => `${text.replace(/\.+$/, "")}.`;

/** Why the watch does nothing, the first that applies; `null` while nothing is in its way. */
export function watchReason(watch: PullWatchInfo): string | null {
  if (watch.ended) return ENDED[watch.ended];
  if (watch.error) return `The watch does nothing now: ${sentence(watch.error)}`;
  if (!watch.terminal_id) return "This space has no agent to prompt.";
  if (watch.waiting) return `A prompt waits: ${sentence(watch.waiting)}`;
  return null;
}

/** The accessible name and tooltip of the mark of a watch. */
export function watchMarkText(watch: PullWatchInfo): string {
  const reason = watchReason(watch);
  const number = `#${watch.number}`;
  if (watch.ended) {
    return `Watch of pull request ${number} ended: ${reason?.replace(ENDED_PREFIX, "")}`;
  }
  const on = `Watching pull request ${number}`;
  return reason ? `${on}: ${reason}` : on;
}

/**
 * The watches of pull requests of the local server, by space id (#2583). The server owns them:
 * they are read at the start of every server session, after a change and while there is one.
 * Every read also carries the notes of the prompts typed, which go to the notification center and
 * are then acknowledged (#2586).
 * A space of a machine has a qualified id and never matches.
 */
@Injectable({ providedIn: "root" })
export class PullWatch {
  private readonly bridge = inject(TauriBridge);
  private readonly injector = inject(Injector);
  private readonly notifications = inject(NotificationCenter);
  private readonly destroyRef = inject(DestroyRef);
  private readonly list = signal<readonly PullWatchInfo[]>([]);
  readonly watches = computed<ReadonlyMap<string, PullWatchInfo>>(
    () => new Map(this.list().map((w) => [w.space_id, w])),
  );
  private timer: ReturnType<typeof setInterval> | undefined;
  /** Numbers the requests: an answer older than the one shown is dropped. */
  private requests = 0;
  private shown = 0;
  /** The changes run one after the other, so the server gets them in the order of the clicks. */
  private changes: Promise<void> = Promise.resolve();

  constructor() {
    this.destroyRef.onDestroy(() => clearInterval(this.timer));
  }

  /** Reads the watches at the start of every server session (app.config.ts). */
  start(): void {
    const stop = this.injector.get(SpacesStore).onSessionStart(() => void this.read());
    this.destroyRef.onDestroy(stop);
  }

  ofTerminal(terminalId: string): PullWatchInfo | undefined {
    return this.list().find((w) => w.terminal_id === terminalId);
  }

  async read(): Promise<void> {
    const request = ++this.requests;
    try {
      const answer = await this.bridge.invoke("pr_watch_list");
      this.apply(request, answer);
      // Also of an outdated answer: a note is added once, whenever it arrives.
      await this.record(answer);
    } catch {
      // The next read tries again; a server that cannot be reached shows as disconnected.
    }
  }

  /** Adds the notes of a read to the notification center, then acknowledges them. */
  private async record(answer: unknown): Promise<void> {
    const notes = (answer as { notes?: PullWatchNote[] } | undefined)?.notes;
    if (!notes?.length) return;
    this.notifications.recordPullWatch(notes);
    await this.bridge.invoke("pr_watch_ack", { upTo: Math.max(...notes.map((n) => n.seq)) });
  }

  /** Switches the watch of the space on the pull request `number` on, without a number off. */
  set(spaceId: string, number?: number): Promise<void> {
    this.changes = this.changes.then(() => this.change(spaceId, number));
    return this.changes;
  }

  private async change(spaceId: string, number: number | undefined): Promise<void> {
    try {
      const args = number === undefined ? { spaceId } : { spaceId, number };
      const answer = await this.bridge.invoke("pr_watch_set", args);
      // Numbered when it arrived: a read sent before the change does not undo it.
      this.apply(++this.requests, answer);
      // Without a watch nothing polls: a note typed just before is read now.
      if (this.list().length === 0) await this.read();
    } catch (e) {
      this.injector.get(SpaceActions).fail(`Watch pull request: ${String(e)}`);
      await this.read();
    }
  }

  private apply(request: number, answer: unknown): void {
    const watches = (answer as { watches?: PullWatchInfo[] } | undefined)?.watches;
    if (request < this.shown || !Array.isArray(watches)) return;
    this.shown = request;
    this.list.set(watches);
    if (watches.length === 0) {
      clearInterval(this.timer);
      this.timer = undefined;
    } else {
      this.timer ??= setInterval(() => void this.read(), PULL_WATCH_POLL_MS);
    }
  }
}
