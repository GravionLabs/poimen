import { DestroyRef, Injectable, InjectionToken, inject } from "@angular/core";
import { openQuestion } from "./agent-question";
import type { StatusChange } from "./attention";
import { agentName } from "./backend";
import { notificationMessage } from "./notification-center";
import { plainText } from "./plain-text";
import { SettingsStore } from "./settings";
import { agentKind, paneTitle, type Snapshot, type Terminal } from "./snapshot";
import { SpacesStore } from "./spaces-store";
import { TauriBridge } from "./tauri";

/** Whether the poimen window has the focus. */
export const WINDOW_FOCUSED = new InjectionToken<() => boolean>("WINDOW_FOCUSED", {
  providedIn: "root",
  factory: () => () => document.hasFocus(),
});

/**
 * The title and text of the notification of one status change: the agent and what happened, the
 * space and the terminal, and with `showQuestion` what a blocked agent asks.
 */
export function notificationText(
  snapshot: Snapshot,
  pane: Terminal,
  status: StatusChange["status"],
  showQuestion: boolean,
): { title: string; body: string } {
  const kind = pane.hook_agent?.trim() || agentKind(pane);
  const title = notificationMessage(kind ? agentName(kind) : "An agent", status);
  const where = paneTitle(snapshot, pane);
  if (!showQuestion || status !== "blocked") return { title, body: where };
  const question = openQuestion(pane)?.text ?? plainText(pane.agent_message);
  return { title, body: question ? `${where}: ${question}` : where };
}

/**
 * System notifications for an agent that turns blocked, failed or done while the window is not
 * focused. The transitions come from `Attention.observe`; the first snapshot of a backend session
 * sends nothing.
 */
@Injectable({ providedIn: "root" })
export class SystemNotifications {
  private readonly bridge = inject(TauriBridge);
  private readonly prefs = inject(SettingsStore);
  private readonly store = inject(SpacesStore);
  private readonly focused = inject(WINDOW_FOCUSED);
  private fresh = true;

  constructor() {
    const stop = this.store.onSessionStart(() => (this.fresh = true));
    inject(DestroyRef).onDestroy(stop);
  }

  /** Sends the notifications for the transitions of one snapshot. */
  notify(changes: readonly StatusChange[]): void {
    // Every snapshot passes here, so the first one of a session is consumed even when empty.
    const first = this.fresh;
    this.fresh = false;
    if (first || changes.length === 0 || this.focused()) return;
    const settings = this.prefs.settings().systemNotifications;
    if (!settings.enabled) return;
    for (const { paneId, status } of changes) {
      const pane = this.store.pane(paneId);
      if (!settings[status] || !pane) continue;
      const text = notificationText(this.store.all(), pane, status, settings.showQuestion);
      // Agent events never use a toast (docs/STYLEGUIDE.md), so a failure is only logged.
      this.bridge
        .invoke<boolean>("system_notify", { ...text, pane: paneId })
        .catch((e: unknown) => console.warn(`poimen: cannot show a notification: ${String(e)}`));
    }
  }
}
