import {
  ChangeDetectionStrategy,
  Component,
  EventEmitter,
  inject,
  OnInit,
  Output,
  signal,
} from "@angular/core";
import {
  HxGroupedFooter,
  HxGroupedGroup,
  HxGroupedHeader,
  HxGroupedList,
  HxGroupedRow,
} from "@gravionlabs/helix-app";
import { HxMobileShell } from "@gravionlabs/helix-app/workbench";
import { HxButton, HxField, HxListRow, HxMessage, HxSwitch } from "@gravionlabs/helix-ui";
import { Bridge, NotificationPermission, PhoneSettings } from "../bridge";

/** The text of a rejected command. */
function reason(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return String(error);
}

/**
 * The phone's settings: whether it may notify, what reaches it with the app closed (nothing, so
 * the machine's notify hook), and on Android whether it stays connected in the background.
 */
@Component({
  selector: "app-settings-view",
  imports: [
    HxButton,
    HxField,
    HxGroupedFooter,
    HxGroupedGroup,
    HxGroupedHeader,
    HxGroupedList,
    HxGroupedRow,
    HxListRow,
    HxMessage,
    HxMobileShell,
    HxSwitch,
  ],
  templateUrl: "./settings-view.html",
  styles: `
    p {
      margin: 0;
    }

    .permission {
      display: block;
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class SettingsView implements OnInit {
  private readonly bridge = inject(Bridge);

  /** Back to the machines. A decorator output: the specs run without the signal-input transform. */
  @Output() readonly closed = new EventEmitter<void>();

  protected readonly permission = signal<NotificationPermission | null>(null);
  protected readonly settings = signal<PhoneSettings | null>(null);
  protected readonly saving = signal(false);
  protected readonly error = signal<string | null>(null);

  ngOnInit(): void {
    void this.load();
  }

  private async load(): Promise<void> {
    try {
      const [permission, settings] = await Promise.all([
        this.bridge.notificationPermission(false),
        this.bridge.settings(),
      ]);
      this.permission.set(permission);
      this.settings.set(settings);
    } catch (error) {
      this.error.set(reason(error));
    }
  }

  protected async allow(): Promise<void> {
    this.error.set(null);
    try {
      this.permission.set(await this.bridge.notificationPermission(true));
    } catch (error) {
      this.error.set(reason(error));
    }
  }

  protected async setStayConnected(event: Event): Promise<void> {
    const box = event.target as HTMLInputElement;
    const on = box.checked;
    this.error.set(null);
    this.saving.set(true);
    try {
      this.settings.set(await this.bridge.setStayConnected(on));
    } catch (error) {
      box.checked = !on;
      this.error.set(reason(error));
    } finally {
      this.saving.set(false);
    }
  }
}
