import { Injectable, computed, effect, inject, signal, untracked } from "@angular/core";
import { AgentConfirm } from "./agent-confirm";
import { AgentGrants } from "./agent-grants";
import { AgentPrompts } from "./agent-prompt";
import { NotificationCenter } from "./notification-center";
import { Schedules } from "./schedules";
import { SpaceActions } from "./space-actions";
import { SpacesStore, type BackendStatus } from "./spaces-store";
import { QuitGuard } from "./quit-guard";
import { TauriBridge } from "./tauri";

/** What the open confirmation will do: restart an outdated server, or stop it and quit. */
export type ServerAction = "restart" | "quit";

/** The notice for a running server that is not the bundled one; `null` when it is fine. */
export function serverNotice(status: BackendStatus | null): string | null {
  if (status?.state === "outdated") {
    return `poimen-server ${status.running ?? "?"} is running, ${status.bundled ?? "?"} is installed`;
  }
  if (status?.state === "incompatible") {
    const version = status.running ? ` ${status.running}` : "";
    const protocol = status.protocol === undefined ? "" : ` (protocol ${status.protocol})`;
    return `poimen-server${version}${protocol} is running and does not match this poimen`;
  }
  return null;
}

/** What `auto_restart_server` did (`server_auto_restart.rs`). */
interface AutoRestartStatus {
  state: "restarted" | "held" | "failed";
  reason?: string | null;
}

/** What `recover_server` did (`server_recovery.rs`). */
interface Recovery {
  state: "started" | "connected" | "ignored" | "held" | "failed";
  reason?: string | null;
  log?: string;
  status?: BackendStatus | null;
}

/** An error value as text. */
function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  return error instanceof Error ? error.message : JSON.stringify(error);
}

/**
 * The outdated or incompatible poimen-server and the "Quit poimen and stop server" command.
 * Stopping the server ends every terminal; a restart only those that do not run in a PTY host the
 * next server adopts (`survives_restart`, ADR 0009). Nothing happens without the confirmation
 * that names them; "Later" keeps the old server for this app session (in memory only).
 *
 * An outdated local server is restarted without the notice when the restart loses nothing (#1293):
 * no prompt draft or pending question here, and the backend, after reading the running server,
 * finds every terminal kept and no grant or waiting client. At most once per app session; a failed
 * restart shows the notice with the error. `incompatible` and machines are never restarted by
 * themselves.
 *
 * When the connection to the local server ends, `recover_server` starts it again if it crashed
 * (not when it was stopped on purpose, and at most once in ten minutes) and the notification
 * center says so.
 */
@Injectable({ providedIn: "root" })
export class ServerRestart {
  private readonly bridge = inject(TauriBridge);
  private readonly quitGuard = inject(QuitGuard);
  private readonly store = inject(SpacesStore);
  private readonly schedules = inject(Schedules);
  private readonly prompts = inject(AgentPrompts);
  private readonly grants = inject(AgentGrants);
  private readonly confirms = inject(AgentConfirm);
  private readonly actions = inject(SpaceActions);
  private readonly notifications = inject(NotificationCenter);

  private readonly _later = signal(false);
  /** The automatic restart: not asked yet, running, or decided (done, held or failed). */
  private readonly _auto = signal<"idle" | "running" | "decided">("idle");
  private readonly _autoError = signal<string | null>(null);
  private readonly _action = signal<ServerAction | null>(null);
  private readonly _busy = signal(false);
  private readonly _error = signal<string | null>(null);

  /** The open confirmation; `null` when none. */
  readonly action = this._action.asReadonly();
  readonly busy = this._busy.asReadonly();
  readonly error = this._error.asReadonly();

  /**
   * The notice of the status bar; `null` when the server is fine, "Later" was chosen or the
   * automatic restart runs. Names the error of a failed automatic restart.
   */
  readonly notice = computed(() => {
    if (this._later() || this._auto() === "running") return null;
    const notice = serverNotice(this.store.backend());
    const error = this._autoError();
    return notice && error ? `${notice}; the automatic restart failed: ${error}` : notice;
  });

  constructor() {
    effect(() => {
      if (this.store.backend()?.state === "outdated") untracked(() => void this.autoRestart());
    });
    effect(() => {
      if (this.store.losses() > 0) untracked(() => void this.recover());
    });
  }

  /** The terminals the open action would end, by name: all on quit, on a restart the ones not adopted. */
  readonly terminals = computed(() =>
    this.store
      .snapshot()
      .terminals.filter((t) => this._action() === "quit" || !t.survives_restart)
      .map((t) => t.label || t.terminal_id),
  );

  /** How many terminals keep running through the open action (a restart only). */
  readonly kept = computed(() =>
    this._action() === "restart"
      ? this.store.snapshot().terminals.filter((t) => t.survives_restart).length
      : 0,
  );

  /** What a quit means for the active schedules (#1309); `null` on a restart or without one. */
  readonly schedulesNote = computed(() => {
    const count = this._action() === "quit" ? this.schedules.active().length : 0;
    if (count === 0) return null;
    const stop = count === 1 ? "schedule stops" : "schedules stop";
    return `${count} ${stop} until the server runs again; runs missed for more than 12 hours are not caught up.`;
  });

  /** "Later": the old server stays and the notice is gone for this session. */
  later(): void {
    this._later.set(true);
  }

  askRestart(): void {
    this.open("restart");
  }

  askQuit(): void {
    this.open("quit");
  }

  cancel(): void {
    if (this._busy()) return;
    this._action.set(null);
    this._error.set(null);
  }

  /** Runs the confirmed action; an error keeps the confirmation open. */
  async confirm(): Promise<void> {
    const action = this._action();
    if (!action || this._busy()) return;
    this._busy.set(true);
    this._error.set(null);
    try {
      if (action === "quit") {
        if (!(await this.quitGuard.confirm())) return;
        await this.bridge.invoke("quit_and_stop_server");
        return;
      }
      const status = await this.bridge.invoke<BackendStatus | undefined>("restart_server");
      if (status?.state === "failed") {
        this._error.set(status.reason ?? "poimen-server could not be restarted");
        return;
      }
      this._action.set(null);
      // The new server answers: the status becomes `running` and the snapshot is read again.
      await this.store.ensureBackend();
    } catch (error) {
      this._error.set(errorText(error));
    } finally {
      this._busy.set(false);
    }
  }

  /** What of this app a restart would lose; `null` when nothing. */
  private liveHere(): string | null {
    if (this.prompts.drafts().size > 0) return "a prompt draft is open";
    if (this.grants.waiting() > 0) return "a grant request waits for an answer";
    if (this.confirms.waiting() > 0) return "an agent waits for a confirmation";
    return null;
  }

  /**
   * Restarts the outdated local server when nothing would be lost; decides once per app session.
   * Held: the notice and the confirmation stay as they are.
   */
  async autoRestart(): Promise<void> {
    const status = this.store.backend();
    if (status?.state !== "outdated" || this._auto() !== "idle") return;
    this._auto.set("running");
    try {
      if (this.liveHere() !== null) return;
      const result = await this.bridge.invoke<AutoRestartStatus | undefined>("auto_restart_server");
      if (result?.state === "restarted") {
        await this.store.ensureBackend();
        this.actions.notify(
          `poimen restarted poimen-server ${status.running ?? "?"} as ${status.bundled ?? "?"}; every terminal kept running`,
          "success",
        );
        return;
      }
      if (result?.state === "failed") {
        this._autoError.set(result.reason ?? "poimen-server could not be restarted");
        // The old server may be gone: ensure_backend starts the bundled one or reports why not.
        await this.store.ensureBackend();
      }
    } catch (error) {
      this._autoError.set(errorText(error));
    } finally {
      this._auto.set("decided");
    }
  }

  /** Asks for the start of a crashed server; the backend decides and serializes the starts. */
  private async recover(): Promise<void> {
    try {
      const result = await this.bridge.invoke<Recovery | undefined>("recover_server");
      if (result?.state === "started") {
        this.notifications.recordFailure(
          "poimen-server",
          `poimen-server ended unexpectedly and was started again; see ${result.log}`,
          Date.now(),
        );
      }
      if (result?.status) await this.store.recovered(result.status);
      if (result?.state === "held" || result?.state === "failed") {
        this.store.recoveryStopped(result.reason ?? "poimen-server could not be started");
      }
    } catch (error) {
      this.store.recoveryStopped(errorText(error));
    }
  }

  private open(action: ServerAction): void {
    this._error.set(null);
    this._action.set(action);
  }
}
