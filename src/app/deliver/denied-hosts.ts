import { ChangeDetectionStrategy, Component, Input, computed, inject, signal } from "@angular/core";
import { HxButton, HxMessage } from "@gravionlabs/helix-ui";
import { runsOfSpace } from "../bottom-panel/run-events";
import { splitId } from "../core/qualified-id";
import { paneDir, type Terminal } from "../core/snapshot";
import { TauriBridge } from "../core/tauri";
import { Deliver } from "./deliver";
import { SANDBOX_GUIDE } from "./sandbox-guide";
import type { RunDenied, RunEventRow } from "./run-wire";

/** Each refused host of `rows` once: the last row of a host and port wins. */
export function deniedOf(rows: readonly RunEventRow[]): RunDenied[] {
  const hosts = new Map<string, RunDenied>();
  for (const { denied } of rows) {
    if (denied) hosts.set(`${denied.host}:${denied.port}`, denied);
  }
  return [...hosts.values()];
}

/**
 * Whether "Allow this host" can add the refused `host`: `valid_host` of poimen-core for a host as
 * it is recorded (lowercase, no port), so an address, `localhost` or a dotless name is none.
 */
export function canBeAllowed(host: string): boolean {
  const labels = host.split(".");
  const last = labels.at(-1)!;
  return (
    host.length <= 253 &&
    labels.length >= 2 &&
    labels.every((l) => /^(?!-)[a-z0-9-]{1,63}(?<!-)$/.test(l)) &&
    !/^([0-9]+|0x[0-9a-f]*)$/.test(last) &&
    last !== "localhost"
  );
}

/**
 * The hosts a sandbox refused (#2165), each with "Allow this host", which adds it to the user's
 * list on the machine of the run; the next request passes. Either the rows of a run (`events`,
 * `machine`) or a `pane`, whose sandbox run is looked up among the runs of its repository.
 */
@Component({
  selector: "app-denied-hosts",
  imports: [HxButton, HxMessage],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./denied-hosts.html",
  styles: `
    :host {
      display: block;
    }
    :host(.overlay) {
      position: absolute;
      top: var(--h-space-2);
      left: var(--h-space-2);
      z-index: 1;
      max-height: 50%;
      overflow: auto;
    }
    :host(.overlay) ul {
      padding: var(--h-space-2);
      background: var(--h-content-background);
      border: 1px solid var(--h-content-border-color);
      border-radius: var(--h-border-radius-md);
    }
    ul {
      display: flex;
      flex-direction: column;
      gap: var(--h-space-2);
      margin: 0;
      padding: 0;
      list-style: none;
    }
    li {
      display: flex;
      flex-wrap: wrap;
      gap: var(--h-space-2);
      align-items: center;
      font-size: var(--h-font-size-sm);
    }
  `,
})
export class DeniedHosts {
  private readonly bridge = inject(TauriBridge);
  private readonly deliver = inject(Deliver);

  // Decorator inputs set into signals: the specs run without the signal-input transform.
  private readonly rows = signal<readonly RunEventRow[]>([]);
  private readonly runMachine = signal<string | undefined>(undefined);
  private readonly shownPane = signal<Terminal | undefined>(undefined);
  @Input() set events(value: readonly RunEventRow[]) {
    this.rows.set(value);
  }
  @Input() set machine(value: string | undefined) {
    this.runMachine.set(value);
  }
  @Input() set pane(value: Terminal | undefined) {
    this.shownPane.set(value);
  }

  protected readonly hosts = computed(() => {
    const pane = this.shownPane();
    if (!pane) return deniedOf(this.rows());
    const terminal = splitId(pane.terminal_id).id;
    const runs = runsOfSpace(this.deliver.cards(), paneDir(pane), pane.machine);
    return deniedOf(
      runs
        .filter((r) => r.status.host["poimen.sandbox"] === terminal)
        .flatMap((r) => r.status.events),
    );
  });

  protected readonly canBeAllowed = canBeAllowed;
  protected readonly allowed = signal<ReadonlySet<string>>(new Set());
  protected readonly sending = signal(false);
  protected readonly error = signal("");

  protected async allow(host: string): Promise<void> {
    const pane = this.shownPane();
    const machine = pane ? pane.machine : this.runMachine();
    this.sending.set(true);
    this.error.set("");
    try {
      await this.bridge.invoke("sandbox_allow_host", {
        host,
        machine: machine ?? null,
      });
      this.allowed.update((set) => new Set(set).add(host));
    } catch (e) {
      this.error.set(String(e));
    } finally {
      this.sending.set(false);
    }
  }

  protected guide(): void {
    void this.bridge.openUrl(SANDBOX_GUIDE);
  }
}
