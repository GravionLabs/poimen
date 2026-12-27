import { DestroyRef, Injectable, inject, signal } from "@angular/core";
import { TauriBridge } from "./tauri";
import { formatTokens } from "./transcripts";

/** Token totals of an agent session (`poimen_core::transcripts::Totals`, the `tokens` event). */
export interface TokenTotals {
  input: number;
  output: number;
  cache_read: number;
  cache_creation: number;
}

/** The usage of one message with its time (`poimen_core::transcripts::Sample`), `at` in ms. */
export interface TokenSample extends TokenTotals {
  at: number;
}

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null;
const count = (v: unknown): number | null =>
  typeof v === "number" && Number.isFinite(v) && v >= 0 ? v : null;

/** Four non-negative counts, else `null`. */
export function parseTotals(raw: unknown): TokenTotals | null {
  if (!isObject(raw)) return null;
  const [input, output, cache_read, cache_creation] = [
    count(raw["input"]),
    count(raw["output"]),
    count(raw["cache_read"]),
    count(raw["cache_creation"]),
  ];
  if (input === null || output === null || cache_read === null || cache_creation === null) {
    return null;
  }
  return { input, output, cache_read, cache_creation };
}

/** Reads a `tokens` event payload `{ terminal_id, totals }`; anything else is `null`. */
export function parseTokensEvent(
  raw: unknown,
): { id: string; totals: TokenTotals; samples: TokenSample[] } | null {
  if (!isObject(raw) || typeof raw["terminal_id"] !== "string") return null;
  const totals = parseTotals(raw["totals"]);
  return totals ? { id: raw["terminal_id"], totals, samples: parseSamples(raw["samples"]) } : null;
}

/** The samples of a `tokens` event; one that is malformed or has no readable time is skipped. */
export function parseSamples(raw: unknown): TokenSample[] {
  if (!Array.isArray(raw)) return [];
  const out: TokenSample[] = [];
  for (const item of raw) {
    const totals = parseTotals(item);
    const at = isObject(item) && typeof item["at"] === "string" ? Date.parse(item["at"]) : NaN;
    if (totals && Number.isFinite(at)) out.push({ ...totals, at });
  }
  return out;
}

/**
 * What the samples within `[from, to]` (both included) add up to (#896); `null` without a sample
 * in the window, so a run the session did nothing for shows no total.
 */
export function windowTotals(
  samples: readonly TokenSample[],
  from: number,
  to: number,
): TokenTotals | null {
  return sumTotals(samples.filter((s) => s.at >= from && s.at <= to));
}

/** Sum of the totals of several panes; `null` when none has any (a space of plain shells). */
export function sumTotals(list: readonly (TokenTotals | undefined)[]): TokenTotals | null {
  const known = list.filter((t): t is TokenTotals => t !== undefined);
  if (known.length === 0) return null;
  return known.reduce((a, t) => ({
    input: a.input + t.input,
    output: a.output + t.output,
    cache_read: a.cache_read + t.cache_read,
    cache_creation: a.cache_creation + t.cache_creation,
  }));
}

/** Everything the session has used, the four counts together. */
export function totalCount(t: TokenTotals): number {
  return t.input + t.output + t.cache_read + t.cache_creation;
}

/** Compact total of a space row: `1.2M`. */
export function compactTotal(t: TokenTotals): string {
  return formatTokens(totalCount(t));
}

/** Tooltip text: the four counts. */
export function totalsTip(t: TokenTotals): string {
  return (
    `Tokens ${formatTokens(totalCount(t))}: input ${formatTokens(t.input)}, ` +
    `output ${formatTokens(t.output)}, cache read ${formatTokens(t.cache_read)}, ` +
    `cache write ${formatTokens(t.cache_creation)}`
  );
}

/** Wait before a refused watch is asked again; it doubles with every refusal up to the cap. */
const WATCH_RETRY_MS = 2000;
const WATCH_RETRY_MAX_MS = 60_000;

/** One followed terminal; a new object per follow, so a late answer of a dropped one is ignored. */
interface Follow {
  readonly session: string;
  /** The wait after the last refusal. */
  wait?: number;
  retry?: ReturnType<typeof setTimeout>;
}

/**
 * Follows the token usage of agent panes (#895): one backend watch per pane (a file watch for a
 * local pane, `agent.transcript` for a machine's), the totals by terminal id. A pane that stops
 * being followed, or whose watch fails (offline machine, no transcript), has no total. A watch the
 * backend refuses (no transcript yet) is asked again after a growing wait; one that fails with an
 * error is asked again on the next change of the panes.
 */
@Injectable({ providedIn: "root" })
export class TokenTotalsService {
  private readonly bridge = inject(TauriBridge);
  private readonly _totals = signal<ReadonlyMap<string, TokenTotals>>(new Map());
  readonly totals = this._totals.asReadonly();
  private readonly _samples = signal<ReadonlyMap<string, readonly TokenSample[]>>(new Map());
  /**
   * The timestamped usage per terminal (#896), for the window of a deliver run. Kept when a watch
   * fails (an offline machine keeps its last samples), dropped when the pane leaves.
   */
  readonly samples = this._samples.asReadonly();
  /** Terminal id to what it is followed for. */
  private readonly followed = new Map<string, Follow>();
  private listening: Promise<() => void> | null = null;

  constructor() {
    inject(DestroyRef).onDestroy(() => {
      void this.listening?.then((stop) => stop());
      for (const id of [...this.followed.keys()]) this.drop(id);
    });
  }

  /** Follows exactly `panes` (terminal id to session id); the others are dropped. */
  async follow(panes: ReadonlyMap<string, string>): Promise<void> {
    this.listening ??= this.bridge.listen<unknown>("tokens", (raw) => {
      const event = parseTokensEvent(raw);
      if (event && this.followed.has(event.id)) {
        this.set(event.id, event.totals);
        this.setSamples(event.id, event.samples);
      }
    });
    for (const [id, { session }] of [...this.followed]) {
      if (panes.get(id) === session) continue;
      this.drop(id);
      this.set(id, undefined);
      this.setSamples(id, undefined);
    }
    const starts: Promise<void>[] = [];
    for (const [id, session] of panes) {
      if (this.followed.has(id)) continue;
      const entry: Follow = { session };
      this.followed.set(id, entry);
      starts.push(this.start(id, entry));
    }
    await Promise.all(starts);
  }

  private async start(id: string, entry: Follow): Promise<void> {
    let following: boolean;
    let failed = false;
    try {
      following = await this.bridge.invoke<boolean>("tokens_watch", { terminalId: id });
    } catch {
      following = false;
      failed = true;
    }
    // Dropped or replaced while the request ran: the backend watch of the new one wins.
    if (this.followed.get(id) !== entry) return;
    if (following) {
      entry.wait = undefined;
      return;
    }
    this.set(id, undefined);
    if (failed) {
      // Asked again on the next change of the panes (a machine may be back).
      this.followed.delete(id);
      return;
    }
    // Stays followed, so a change of the panes does not ask: the transcript may appear later.
    entry.wait = Math.min(entry.wait ? entry.wait * 2 : WATCH_RETRY_MS, WATCH_RETRY_MAX_MS);
    entry.retry = setTimeout(() => void this.start(id, entry), entry.wait);
  }

  private drop(id: string): void {
    clearTimeout(this.followed.get(id)?.retry);
    this.followed.delete(id);
    this.stopWatch(id);
  }

  private stopWatch(id: string): void {
    void this.bridge.invoke("tokens_unwatch", { terminalId: id }).catch(() => undefined);
  }

  private setSamples(id: string, samples: readonly TokenSample[] | undefined): void {
    this._samples.update((map) => {
      if (samples === undefined && !map.has(id)) return map;
      const next = new Map(map);
      if (samples) next.set(id, samples);
      else next.delete(id);
      return next;
    });
  }

  private set(id: string, totals: TokenTotals | undefined): void {
    this._totals.update((map) => {
      if (totals === undefined && !map.has(id)) return map;
      const next = new Map(map);
      if (totals) next.set(id, totals);
      else next.delete(id);
      return next;
    });
  }
}
