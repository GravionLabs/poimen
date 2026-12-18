import { DestroyRef, Injectable, Injector, computed, inject, signal } from "@angular/core";
import { NotificationCenter } from "./notification-center";
import { SafeOutputRuns } from "./safe-output-runs";
import { ScriptSchedules } from "./script-schedules";
import {
  activeSchedules,
  scheduleHint,
  scheduledRuns,
  type ScheduleAlert,
  type ScheduleList,
} from "./schedules-model";
import type { SpacesStore } from "./spaces-store";
import { TauriBridge } from "./tauri";

/** How often the list is read again while a view shows it. */
export const SCHEDULES_POLL_MS = 5000;

/**
 * The schedules of the local poimen-server (#1000) for the settings page, the Runs view, the
 * status bar and the quit confirmation. The server and the user config own them: this reads
 * `schedules_list` while someone watches, and the switches write the config.
 */
@Injectable({ providedIn: "root" })
export class Schedules {
  private readonly bridge = inject(TauriBridge);
  private readonly center = inject(NotificationCenter);
  private readonly scripts = inject(ScriptSchedules);
  private readonly injector = inject(Injector);
  private reading: Promise<void> | undefined;
  private readonly _list = signal<ScheduleList>({ paused: false, schedules: [] });
  private readonly _error = signal<string | null>(null);
  /** The last read failed (an older or unreachable server): the list may not be true. */
  private readonly _unread = signal(false);
  private watchers = 0;
  private timer: ReturnType<typeof setInterval> | undefined;

  readonly list = this._list.asReadonly();
  /** Why the list could not be read or a switch not written. */
  readonly error = this._error.asReadonly();
  readonly runs = computed(() => scheduledRuns(this._list()));
  /** The schedules the server runs next; none when the last read failed. */
  readonly active = computed(() => (this._unread() ? [] : activeSchedules(this._list())));
  /** The status bar hint; `null` when there is nothing to say or the last read failed. */
  readonly hint = computed(() => (this._unread() ? null : scheduleHint(this._list(), Date.now())));

  /** Reads the list now and every few seconds until the caller is destroyed. */
  watch(owner: DestroyRef): void {
    if (this.watchers++ === 0) {
      this.timer = setInterval(() => void this.refresh(), SCHEDULES_POLL_MS);
    }
    owner.onDestroy(() => {
      if (--this.watchers === 0) clearInterval(this.timer);
    });
    void this.refresh();
  }

  /**
   * For the life of the app: watches the list for the status bar and reads the alerts at the start
   * of every server session, so also what happened while closed. At the same time the
   * registrations of agent script schedules are brought in line with their consent (#1357).
   */
  follow(store: Pick<SpacesStore, "onSessionStart">, owner: DestroyRef): void {
    owner.onDestroy(store.onSessionStart(() => void this.readAlerts()));
    this.scripts.follow(store, owner);
    this.injector.get(SafeOutputRuns).follow(owner);
    this.watch(owner);
  }

  /**
   * Adds the alerts of failed and skipped runs (#1308) to the notification center and
   * acknowledges them.
   */
  readAlerts(): Promise<void> {
    this.reading ??= this.takeAlerts().finally(() => (this.reading = undefined));
    return this.reading;
  }

  private async takeAlerts(): Promise<void> {
    try {
      const result = await this.bridge.invoke<{ alerts?: ScheduleAlert[] } | undefined>(
        "schedules_alerts",
      );
      const alerts = result?.alerts;
      if (!Array.isArray(alerts) || alerts.length === 0) return;
      this.center.recordSchedules(alerts);
      const upTo = Math.max(...alerts.map((a) => a.seq));
      await this.bridge.invoke("schedules_ack_alerts", { upTo });
    } catch {
      // The next read tries again; the center adds no alert twice. A server that cannot be
      // reached shows as disconnected, and `refresh` reports its own error.
    }
  }

  async refresh(): Promise<void> {
    void this.readAlerts();
    try {
      const list = await this.bridge.invoke<ScheduleList | undefined>("schedules_list");
      if (!Array.isArray(list?.schedules)) return;
      this._list.set(list);
      this._unread.set(false);
      this._error.set(null);
    } catch (e) {
      this._unread.set(true);
      this._error.set(`Schedules could not be read: ${String(e)}`);
    }
  }

  /** `false` when the switch was not written. */
  setEnabled(key: string, enabled: boolean): Promise<boolean> {
    return this.write("set_schedule_enabled", { key, enabled });
  }

  /** The switch of a script schedule: `triggers.disabledScripts`, not the script (#1358). */
  setScriptEnabled(root: string, path: string, enabled: boolean): Promise<boolean> {
    return this.write("set_script_schedule_enabled", { root, path, enabled });
  }

  setPaused(paused: boolean): Promise<boolean> {
    return this.write("set_schedules_paused", { paused });
  }

  private async write(command: string, args: Record<string, unknown>): Promise<boolean> {
    try {
      await this.bridge.invoke(command, args);
    } catch (e) {
      await this.refresh();
      this._error.set(`The schedule could not be changed: ${String(e)}`);
      return false;
    }
    await this.refresh();
    return true;
  }
}
