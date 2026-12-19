import { ChangeDetectionStrategy, Component, Input, signal } from "@angular/core";
import { HxTag } from "@gravionlabs/helix-ui";
import { Machine, MachineStatus } from "../bridge";

/** The words of a connection state. */
export function statusLabel(status: MachineStatus): string {
  switch (status.state) {
    case "connected":
      return `Connected · poimen ${status.version}`;
    case "connecting":
      return "Connecting…";
    case "waiting":
      return `Offline · retry in ${Math.ceil(status.retryInMs / 1000)} s`;
  }
}

/** The paired machines with the state of their connection. */
@Component({
  selector: "app-machine-list",
  imports: [HxTag],
  templateUrl: "./machine-list.html",
  styles: `
    .machines {
      display: flex;
      flex-direction: column;
      gap: var(--h-space-2);
      margin: 0;
      padding: 0;
      list-style: none;
    }

    .machine {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: var(--h-space-2);
      padding: var(--h-space-3);
      border: 1px solid var(--h-border-panel);
      border-radius: var(--h-border-radius-md);
      background: var(--h-surface-card);
    }

    .name {
      flex: 1;
      font-weight: 600;
    }

    .detail {
      flex-basis: 100%;
      color: var(--h-text-muted-color);
      font-size: var(--h-font-size-xs);
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class MachineList {
  /** A decorator input (set into a signal): the specs run without the signal-input transform. */
  protected readonly list = signal<readonly Machine[]>([]);
  @Input({ required: true }) set machines(machines: readonly Machine[]) {
    this.list.set(machines);
  }

  protected readonly label = statusLabel;

  protected severity(status: MachineStatus): "success" | "secondary" | "warn" {
    if (status.state === "connected") return "success";
    return status.state === "waiting" ? "warn" : "secondary";
  }
}
