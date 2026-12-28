import {
  ChangeDetectionStrategy,
  Component,
  EventEmitter,
  Input,
  Output,
  signal,
} from "@angular/core";
import { HxButton, HxMessage, HxTag } from "@gravionlabs/helix-ui";
import { Machine, MachineStatus } from "../bridge";
import { clock, secondsLeft } from "../clock";
import { EMPTY, lastSeenLabel, Snapshot } from "./machine-model";
import { MachineSpaces } from "./machine-spaces";

/** The words of a connection state. */
export function statusLabel(status: MachineStatus): string {
  switch (status.state) {
    case "connected":
      return `Connected · poimen ${status.version}`;
    case "connecting":
      return "Connecting…";
    case "waiting":
      return "Unreachable";
    case "pairAgain":
      return "Pair again";
    case "notAccepted":
      return "This machine no longer accepts this phone";
  }
}

/** The paired machines with the state of their connection and their spaces. A machine that cannot
 * be reached keeps its place and its last known spaces, marked, with when it was last seen. Each
 * machine offers **Remove**, which the app confirms. */
@Component({
  selector: "app-machine-list",
  imports: [HxButton, HxMessage, HxTag, MachineSpaces],
  templateUrl: "./machine-list.html",
  styles: `
    :host {
      display: flex;
      flex-direction: column;
      gap: var(--h-space-2);
    }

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
      flex-direction: column;
      gap: var(--h-space-2);
      padding: var(--h-space-3);
      border: 1px solid var(--h-border-panel);
      border-radius: var(--h-border-radius-md);
      background: var(--h-surface-card);
    }

    .head {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: var(--h-space-2);
    }

    .name {
      flex: 1;
      margin: 0;
      font-size: var(--h-font-size-md);
      font-weight: 600;
    }

    .detail {
      margin: 0;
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

  private readonly snapshotsById = signal<ReadonlyMap<string, Snapshot>>(new Map());
  @Input() set snapshots(snapshots: ReadonlyMap<string, Snapshot>) {
    this.snapshotsById.set(snapshots);
  }

  /** Why the machines' data cannot be received, shown above the list with a retry. */
  protected readonly error = signal<string | null>(null);
  @Input() set startError(error: string | null) {
    this.error.set(error);
  }
  @Output() readonly retryStart = new EventEmitter<void>();
  /** The user asked to remove a machine; nothing is removed yet. */
  @Output() readonly remove = new EventEmitter<Machine>();

  protected readonly label = statusLabel;

  protected snapshotOf(machineId: string): Snapshot {
    return this.snapshotsById().get(machineId) ?? EMPTY;
  }

  protected lastSeen(lastSeen: number | null): string {
    return lastSeenLabel(lastSeen, Date.now());
  }

  /** Runs while a machine waits for its next attempt. */
  private readonly now = clock(() => this.list().some((m) => m.retryAt !== null));

  /** When the next attempt comes; at 0 it starts, which the core reports a moment later. */
  protected retry(machine: Machine): string {
    const left = secondsLeft(machine.retryAt ?? 0, this.now());
    return left > 0 ? `retry in ${left} s` : "connecting…";
  }

  protected severity(status: MachineStatus): "success" | "secondary" | "warn" {
    if (status.state === "connected") return "success";
    return status.state === "connecting" ? "secondary" : "warn";
  }
}
