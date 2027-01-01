import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  inject,
  OnInit,
  signal,
} from "@angular/core";
import {
  HxButton,
  HxConfirmationService,
  HxConfirmDialog,
  HxMessage,
  HxProgressSpinner,
} from "@gravionlabs/helix-ui";
import { HxMobileShell } from "@gravionlabs/helix-app/workbench";
import { Bridge, Machine, NotificationPermission } from "./bridge";
import { Fleet } from "./machines/fleet";
import { MachineList } from "./machines/machine-list";
import { PairingView } from "./pairing/pairing-view";
import { SettingsView } from "./settings/settings-view";

/** What the app shows. */
type View = "machines" | "pairing" | "settings";

/** The phone app: the paired machines, the pairing of a new one, or the settings. */
@Component({
  selector: "app-root",
  imports: [
    HxButton,
    HxConfirmDialog,
    HxMessage,
    HxMobileShell,
    HxProgressSpinner,
    MachineList,
    PairingView,
    SettingsView,
  ],
  templateUrl: "./app.html",
  styles: `
    .home {
      display: flex;
      flex-direction: column;
      gap: var(--h-space-4);
      padding-block: var(--h-space-2) var(--h-space-4);
    }

    /* The list brings its own inset. */
    .home > :not(app-machine-list) {
      margin-inline: var(--h-space-4);
    }

    .start-space {
      width: var(--h-space-3);
    }

    hx-progress-spinner {
      width: 2.5rem;
      height: 2.5rem;
    }

    .empty {
      margin-block: 0;
      color: var(--h-text-muted-color);
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class App implements OnInit {
  private readonly bridge = inject(Bridge);
  private readonly destroyRef = inject(DestroyRef);
  protected readonly fleet = inject(Fleet);
  private readonly confirmation = inject(HxConfirmationService);

  protected readonly machines = signal<readonly Machine[] | null>(null);
  protected readonly loadError = signal<string | null>(null);
  protected readonly view = signal<View>("machines");
  /** The name of the machine removed last, which still lists this phone. */
  protected readonly removed = signal<string | null>(null);
  protected readonly removeError = signal<string | null>(null);
  /** Whether the phone may notify; `null` until read. */
  protected readonly permission = signal<NotificationPermission | null>(null);

  ngOnInit(): void {
    void this.bridge
      .onMachinesChanged(() => void this.refresh())
      .then((stop) => this.destroyRef.onDestroy(stop));
    void this.refresh();
    void this.fleet.start();
    void this.readPermission(false);
  }

  /** Reads whether the phone may notify; with `ask`, asks the user when it was not decided. */
  protected async readPermission(ask: boolean): Promise<void> {
    try {
      this.permission.set(await this.bridge.notificationPermission(ask));
    } catch {
      // The settings view shows why; the list does not depend on it.
      this.permission.set(null);
    }
  }

  protected async refresh(): Promise<void> {
    try {
      const machines = await this.bridge.listMachines();
      this.machines.set(machines);
      this.fleet.connections(machines);
      this.loadError.set(null);
    } catch (error) {
      this.loadError.set(String(error));
    }
  }

  /** Removes `machine` once the user confirmed; the focus starts on Cancel. */
  protected async remove(machine: Machine): Promise<void> {
    const confirmed = await this.confirmation.confirmAsync({
      header: "Remove machine",
      message: `Remove ${machine.name}? Using it again needs a new pairing.`,
      acceptLabel: "Remove",
      rejectLabel: "Cancel",
      acceptSeverity: "danger",
    });
    if (!confirmed) return;
    this.removed.set(null);
    this.removeError.set(null);
    try {
      await this.bridge.removeMachine(machine.machineId);
    } catch (error) {
      this.removeError.set(String(error));
      return;
    }
    this.removed.set(machine.name);
    await this.refresh();
  }

  protected pairNew(): void {
    this.removed.set(null);
    this.removeError.set(null);
    this.view.set("pairing");
  }

  /** Back from a pairing: a phone that paired a machine asks to notify right away. */
  protected async closePairing(): Promise<void> {
    const before = this.machines()?.length ?? 0;
    this.view.set("machines");
    await this.refresh();
    if (this.permission() === "prompt" && (this.machines()?.length ?? 0) > before) {
      await this.readPermission(true);
    }
  }

  protected closeSettings(): void {
    this.view.set("machines");
    void this.readPermission(false);
  }
}
