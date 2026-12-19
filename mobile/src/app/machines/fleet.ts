import { DestroyRef, Injectable, inject, signal } from "@angular/core";
import { Bridge, MachineData } from "../bridge";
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
