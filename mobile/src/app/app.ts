import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  inject,
  OnInit,
  signal,
} from "@angular/core";
import { HxButton, HxMessage, HxProgressSpinner } from "@gravionlabs/helix-ui";
import { Bridge, Machine } from "./bridge";
import { Fleet } from "./machines/fleet";
import { MachineList } from "./machines/machine-list";
import { PairingView } from "./pairing/pairing-view";

/** The phone app: the paired machines, or the pairing of a new one. */
@Component({
  selector: "app-root",
  imports: [HxButton, HxMessage, HxProgressSpinner, MachineList, PairingView],
  templateUrl: "./app.html",
  styles: `
    .home {
      display: flex;
      flex-direction: column;
      gap: var(--h-space-4);
      padding: var(--h-space-4);
    }

    h1 {
      margin: 0;
      font-size: var(--h-font-size-lg);
    }

    hx-progress-spinner {
      width: 2.5rem;
      height: 2.5rem;
    }

    .empty {
      margin: 0;
      color: var(--h-text-muted-color);
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class App implements OnInit {
  private readonly bridge = inject(Bridge);
  private readonly destroyRef = inject(DestroyRef);
  protected readonly fleet = inject(Fleet);

  protected readonly machines = signal<readonly Machine[] | null>(null);
  protected readonly loadError = signal<string | null>(null);
  protected readonly pairing = signal(false);

  ngOnInit(): void {
    void this.bridge
      .onMachinesChanged(() => void this.refresh())
      .then((stop) => this.destroyRef.onDestroy(stop));
    void this.refresh();
    void this.fleet.start();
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

  protected closePairing(): void {
    this.pairing.set(false);
    void this.refresh();
  }
}
