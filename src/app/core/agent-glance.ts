import { DestroyRef, Injectable, inject, signal } from "@angular/core";
import { TauriBridge } from "./tauri";
import { parseSubagentEvent } from "./transcripts";

/** What an agent did last, from its main transcript (#1370). */
export interface Glance {
  /** The user's last prompt. */
  prompt?: string;
  /** The agent's last answer. */
  answer?: string;
}

/** A pane whose transcript is followed: its agent session. */
export interface GlanceTarget {
  paneId: string;
  session: string;
}

const KEY_PREFIX = "glance-";
/** A watch that found no transcript yet is tried again this often, this many times. */
const RETRY_MS = 5000;
const RETRIES = 12;

/**
 * The last prompt and answer of agent panes for the cards of the agent board. It follows the
 * transcripts of the panes it is given (`watch`) through the same backend watch as the Output
 * panel, one follower per pane, and drops them when the board goes away. Nothing is stored.
 */
@Injectable()
export class AgentGlance {
  private readonly bridge = inject(TauriBridge);
  private readonly watched = new Map<
    string,
    { session: string; timer?: ReturnType<typeof setTimeout> }
  >();
  private readonly _glances = signal<ReadonlyMap<string, Glance>>(new Map());
  private listening: Promise<() => void> | null = null;
  private destroyed = false;
  readonly glances = this._glances.asReadonly();

  constructor() {
    inject(DestroyRef).onDestroy(() => {
      this.destroyed = true;
      for (const paneId of [...this.watched.keys()]) this.stop(paneId);
      void this.listening?.then((unlisten) => unlisten());
    });
  }

  /** Follows exactly `targets`: new ones start, others (and a changed session) stop. */
  watch(targets: readonly GlanceTarget[]): void {
    if (this.destroyed) return;
    const wanted = new Map(targets.map((t) => [t.paneId, t.session]));
    for (const [paneId, entry] of [...this.watched]) {
      if (wanted.get(paneId) !== entry.session) this.stop(paneId);
    }
    for (const [paneId, session] of wanted) {
      if (!this.watched.has(paneId)) void this.start(paneId, session);
    }
  }

  private async start(paneId: string, session: string): Promise<void> {
    this.watched.set(paneId, { session });
    this.listening ??= this.bridge.listen<unknown>("subagents", (raw) => this.apply(raw));
    await this.listening;
    await this.attempt(paneId, session, 0);
  }

  private async attempt(paneId: string, session: string, n: number): Promise<void> {
    if (this.watched.get(paneId)?.session !== session) return;
    let found = false;
    try {
      found =
        (await this.bridge.invoke<boolean>("subagents_watch", {
          key: KEY_PREFIX + paneId,
          terminalId: paneId,
        })) === true;
    } catch {
      return;
    }
    const entry = this.watched.get(paneId);
    if (found || n >= RETRIES || entry?.session !== session) return;
    entry.timer = setTimeout(() => void this.attempt(paneId, session, n + 1), RETRY_MS);
  }

  private stop(paneId: string): void {
    const entry = this.watched.get(paneId);
    if (!entry) return;
    clearTimeout(entry.timer);
    this.watched.delete(paneId);
    this._glances.update((map) => {
      const next = new Map(map);
      next.delete(paneId);
      return next;
    });
    void this.bridge
      .invoke("subagents_unwatch", { key: KEY_PREFIX + paneId })
      .catch(() => undefined);
  }

  private apply(raw: unknown): void {
    const key =
      typeof raw === "object" && raw !== null ? (raw as { key?: unknown }).key : undefined;
    if (typeof key !== "string" || !key.startsWith(KEY_PREFIX)) return;
    const paneId = key.slice(KEY_PREFIX.length);
    const entry = this.watched.get(paneId);
    const event = parseSubagentEvent(raw);
    if (!entry || !event || event.session !== entry.session || event.update.kind !== "main") return;
    const { last_prompt: prompt, last_message: answer } = event.update;
    this._glances.update((map) => new Map(map).set(paneId, { prompt, answer }));
  }
}
