import { ChangeDetectionStrategy, Component, inject } from "@angular/core";
import { HxSwitch } from "@gravionlabs/helix-ui";
import { SettingsStore, type SoundKind } from "../core/settings";
import { type SystemNotificationSettings } from "../core/system-notification-settings";

/**
 * Setup step `notifications`: the sounds of agent states (`sounds.blocked`, `sounds.done`) and the
 * system notifications (`notifications.enabled`, `.blocked`, `.error`, `.done`). Writes only on a
 * switch; the step sends no notification by itself.
 */
@Component({
  selector: "app-notifications-step",
  imports: [HxSwitch],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./notifications-step.html",
  styleUrl: "./step.css",
})
export class NotificationsStep {
  private readonly store = inject(SettingsStore);

  protected readonly settings = this.store.settings;
  protected readonly kinds: readonly { id: SoundKind; label: string }[] = [
    { id: "blocked", label: "Sound when blocked" },
    { id: "done", label: "Sound when done" },
  ];
  protected readonly notifications: readonly {
    id: keyof SystemNotificationSettings;
    label: string;
  }[] = [
    { id: "enabled", label: "System notifications" },
    { id: "blocked", label: "When blocked" },
    { id: "error", label: "When failed" },
    { id: "done", label: "When done" },
  ];

  /** The audio file of a sound; `null` for the built-in tone or off. */
  protected file(kind: SoundKind): string | null {
    const value = this.settings().sounds[kind];
    return typeof value === "string" ? value : null;
  }

  /** A failed write is reported by the settings store, which restores the switch. */
  protected set(kind: SoundKind, event: Event): void {
    void this.store.setSound(kind, (event.target as HTMLInputElement).checked);
  }

  protected setNotification(key: keyof SystemNotificationSettings, event: Event): void {
    void this.store.setSystemNotification(key, (event.target as HTMLInputElement).checked);
  }
}
