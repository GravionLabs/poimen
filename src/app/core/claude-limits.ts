import { Injectable, Injector, computed, effect, inject, signal, untracked } from "@angular/core";
import type { BackendEvent } from "./backend";
import { Machines } from "./machines";
import { pauseText, windowLabel, type Pausable } from "./pause";
import { SettingsStore } from "./settings";
import { TauriBridge } from "./tauri";

/** One window of an account as `limits_get` returns it. */
export interface LimitReading {
  window: string;
  /** Used share 0 to 1, above 1 for an exceeded budget; absent when the provider did not say. */
  utilization?: number;
  resetsAt?: string;
}

/** An account of a server: the windows of its last success and why its last request failed. */
export interface AccountLimits {
  /** The harness of the account; absent from an older server, which read Claude only. */
  agent?: string;
  account: string;
  readings?: LimitReading[];
  error?: string;
  /** The machine whose server read it; absent for this computer's. */
  machine?: string;
}

/** The answer of `limits_get`. */
export interface LimitsSnapshot {
  accounts?: AccountLimits[];
}

/** The status bar item of the limits. */
export interface LimitsItem {
  /** The tightest window: one percentage (the status bar's narrower forms, #1034). */
  text: string;
  /** Every window with its percentage; the status bar shows it while it has room. Falls back to `text`. */
  full?: string;
  title: string;
  warning: boolean;
}

/** What a pane needs for its pause text. */
export type PausedPane = Pausable & { account?: string; machine?: string };

/** From this use on the item gets the warning color. */
export const WARN_PERCENT = 80;

/** The account of a terminal that was started without one. */
const DEFAULT_ACCOUNT = "default";
/** The harnesses named before their account, with their name; Claude's accounts stand alone. */
const HARNESS_NAMES: Record<string, string> = {
  codex: "Codex",
  copilot: "Copilot",
  opencode: "opencode",
};

function isClaude(a: AccountLimits): boolean {
  return (a.agent ?? "claude") === "claude";
}
/** The key of this computer's readings. */
const LOCAL = "";

function percentText(share: number | undefined): string {
  return share === undefined ? "unknown" : `${Math.round(share * 100)} %`;
}

function resetText(iso: string | undefined): string {
  const at = new Date(iso ?? "");
  return Number.isNaN(at.getTime()) ? "reset unknown" : `resets ${at.toLocaleString()}`;
}

function accountName(a: AccountLimits): string {
  const harness = HARNESS_NAMES[a.agent ?? ""];
  const name = harness ? `${harness} ${a.account}` : a.account;
  return a.machine ? `${a.machine}: ${name}` : name;
}

/**
 * The status bar item: the windows of every account, a warning from 80 %, name, use and reset time
 * in the tooltip. The account is named in the bar unless it is this computer's default Claude login
 * alone.
 * `null` without a known use.
 */
export function limitsItem(accounts: readonly AccountLimits[]): LimitsItem | null {
  const read = accounts.filter((a) => a.readings?.some((r) => r.utilization !== undefined));
  if (read.length === 0) return null;
  const alone =
    read.length === 1 &&
    isClaude(read[0]) &&
    !read[0].machine &&
    read[0].account === DEFAULT_ACCOUNT;
  const prefix = (a: AccountLimits) => (alone ? "" : `${accountName(a)} `);
  let top = { share: -1, text: "" };
  for (const a of read) {
    for (const r of a.readings!) {
      if (r.utilization !== undefined && r.utilization > top.share) {
        const text = `${prefix(a)}${windowLabel(r.window)} ${percentText(r.utilization)}`;
        top = { share: r.utilization, text };
      }
    }
  }
  const full = read.map(
    (a) =>
      prefix(a) +
      a.readings!.map((r) => `${windowLabel(r.window)} ${percentText(r.utilization)}`).join(" · "),
  );
  const lines = accounts.flatMap((a) => [
    accountName(a),
    ...(a.readings ?? []).map(
      (r) => `  ${windowLabel(r.window)}: ${percentText(r.utilization)}, ${resetText(r.resetsAt)}`,
    ),
    ...(a.error ? [`  last request failed: ${a.error}`] : []),
  ]);
  return {
    text: top.text,
    full: full.join(" | "),
    title: `${accounts.every(isClaude) ? "Claude" : "Usage"} limits\n${lines.join("\n")}`,
    warning: top.share * 100 >= WARN_PERCENT,
  };
}

/**
 * The limit state of the servers (ADR 0033, #1512). Each server owns its readings: they are read
 * with `limits_get` and again on its `limits.changed`; the app asks no usage endpoint itself.
 * `usage.claude` off hides the status bar item.
 */
@Injectable({ providedIn: "root" })
export class ClaudeLimits {
  private readonly bridge = inject(TauriBridge);
  private readonly prefs = inject(SettingsStore);
  private readonly machines = inject(Machines);
  private readonly injector = inject(Injector);
  private readonly read = signal<ReadonlyMap<string, AccountLimits[]>>(new Map());
  private readonly reported = new Set<string>();

  /** This computer's accounts, then those of every connected machine. */
  readonly accounts = computed(() => {
    const read = this.read();
    const remote = this.machines
      .machines()
      .filter((m) => m.state === "connected")
      .flatMap((m) => (read.get(m.name) ?? []).map((a) => ({ ...a, machine: m.name })));
    return [...(read.get(LOCAL) ?? []), ...remote];
  });

  /** The item to show; `null` hides it. */
  readonly item = computed(() =>
    this.prefs.settings().usage.claude ? limitsItem(this.accounts()) : null,
  );

  /** Reads the accounts of this computer's server, or of `machine`'s. */
  async refresh(machine?: string): Promise<void> {
    const key = machine ?? LOCAL;
    try {
      const snapshot = await this.bridge.invoke<LimitsSnapshot | null>(
        "limits_get",
        machine ? { machine } : {},
      );
      this.set(key, snapshot?.accounts ?? []);
    } catch (e) {
      this.set(key, []);
      const cause = e instanceof Error ? e.message : String(e);
      if (!this.reported.has(cause)) {
        this.reported.add(cause);
        console.warn(`poimen limits: ${cause}; the limits are not shown`);
      }
    }
  }

  /** Why the agent of `pane` is paused and until when; `undefined` when it is not. */
  pausedText(pane: PausedPane | undefined, now = Date.now()): string | undefined {
    if (!pane?.paused) return undefined;
    const account = pane.account ?? DEFAULT_ACCOUNT;
    const reading = this.read()
      .get(pane.machine ?? LOCAL)
      ?.find((a) => isClaude(a) && a.account === account)
      ?.readings?.find((r) => r.window === pane.paused!.window);
    return pauseText(pane.paused, reading?.utilization, now);
  }

  /** Lets the held agent of a terminal continue (`limits.release`). */
  release(terminalId: string): Promise<void> {
    return this.bridge.invoke("limits_release", { terminalId });
  }

  /** Reads now and follows the changes of every server; returns the stop function. */
  start(): () => void {
    const local = this.bridge.listen<BackendEvent>("backend", ({ kind }) => {
      if (kind === "limits.changed" || kind === "poimen.resync") void this.refresh();
      else if (kind === "poimen.disconnected") this.set(LOCAL, []);
    });
    const remote = this.bridge.listen<{ machine: string; kind: string }>("machine:event", (e) => {
      if (e.kind === "limits.changed") void this.refresh(e.machine);
    });
    let connected = new Set<string>();
    const watch = effect(
      () => {
        const now = new Set(
          this.machines
            .machines()
            .filter((m) => m.state === "connected")
            .map((m) => m.name),
        );
        untracked(() => {
          for (const name of now) if (!connected.has(name)) void this.refresh(name);
          connected = now;
        });
      },
      { injector: this.injector },
    );
    void this.refresh();
    return () => {
      watch.destroy();
      void local.then((stop) => stop());
      void remote.then((stop) => stop());
    };
  }

  private set(key: string, accounts: AccountLimits[]): void {
    this.read.update((m) => new Map(m).set(key, accounts));
  }
}
