import { DestroyRef, Injectable, inject, signal } from "@angular/core";
import { Bridge, Machine, MachineData } from "../bridge";
import { apply, EMPTY, Snapshot } from "./machine-model";

/** What the phone knows of each paired machine, kept live by the core's lists and events. The
 * snapshot of a machine that went away stays, so its last state is shown with the mark. */
@Injectable({ providedIn: "root" })
export class Fleet {
  private readonly bridge = inject(Bridge);
  private readonly destroyRef = inject(DestroyRef);
  private started = false;

  private readonly byMachine = signal<ReadonlyMap<string, Snapshot>>(new Map());
  readonly snapshots = this.byMachine.asReadonly();

  /** The machines that refused this device a permission request since their last connection: a
   * device cannot read its own `allow_approvals`, so the refusal tells it (owner decision
   * 2026-12-18). */
  private readonly approvalsRefused = signal<ReadonlySet<string>>(new Set());

  /** Whether `machineId` refused this device a permission request on this connection. */
  approvalsOff(machineId: string): boolean {
    return this.approvalsRefused().has(machineId);
  }

  /** Notes the refusal of a permission request by `machineId`. */
  refuseApprovals(machineId: string): void {
    this.approvalsRefused.update((all) => new Set(all).add(machineId));
  }

  /** Forgets the refusals of machines whose connection ended: the switch may change on the
   * machine, and the next connection asks again. */
  connections(machines: readonly Machine[]): void {
    const kept = [...this.approvalsRefused()].filter((id) =>
      machines.some((m) => m.machineId === id && m.status.state === "connected"),
    );
    if (kept.length !== this.approvalsRefused().size) this.approvalsRefused.set(new Set(kept));
  }

  /** Listens, then applies what the core sent before, then what arrived meanwhile: a list or a
   * status event carries the whole state, so one applied twice changes nothing. */
  async start(): Promise<void> {
    if (this.started) return;
    this.started = true;
    let early: MachineData[] | null = [];
    const stop = await this.bridge.onMachineData((data) => {
      if (early) early.push(data);
      else this.receive([data]);
    });
    this.destroyRef.onDestroy(stop);
    try {
      this.receive(await this.bridge.machineData());
    } finally {
      const arrived = early;
      early = null;
      this.receive(arrived);
    }
  }

  private receive(data: readonly MachineData[]): void {
    if (data.length === 0) return;
    this.byMachine.update((all) => {
      const next = new Map(all);
      for (const d of data) next.set(d.machineId, apply(next.get(d.machineId) ?? EMPTY, d));
      return next;
    });
  }
}
