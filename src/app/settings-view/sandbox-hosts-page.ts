import { ChangeDetectionStrategy, Component, computed, inject, signal } from "@angular/core";
import { HxButton, HxField, HxInput, HxMessage } from "@gravionlabs/helix-ui";
import { draftSlot } from "../core/editor-drafts";
import { checkHost } from "../core/sandbox-hosts";
import { SettingsStore } from "../core/settings";
import { Deliver } from "../deliver/deliver";
import { DeniedHosts, deniedOf } from "../deliver/denied-hosts";
import type { RunEventRow } from "../deliver/run-wire";

/** The refused hosts of the runs of one computer. */
interface Refused {
  machine: string | undefined;
  events: readonly RunEventRow[];
}

/** Settings > Sandbox > Hosts (ADR 0044): `sandbox.hosts` and the hosts refused recently. */
@Component({
  selector: "app-sandbox-hosts-page",
  imports: [DeniedHosts, HxButton, HxField, HxInput, HxMessage],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./sandbox-hosts-page.html",
  styleUrls: ["./editor-base.css", "./sandbox-page.css"],
})
export class SandboxHostsPage {
  private readonly store = inject(SettingsStore);
  private readonly deliver = inject(Deliver);

  protected readonly hosts = computed(() => this.store.settings().sandbox.hosts);
  /** Each entry with the reason `save_sandbox` refuses it, so the user sees what to remove. */
  protected readonly listed = computed(() =>
    this.hosts().map((entry) => ({ entry, reason: checkHost(entry).reason })),
  );
  protected readonly writeError = this.store.writeError;
  private readonly keptHost = draftSlot<string>("sandbox-hosts-page");
  protected readonly draft = computed(() => this.keptHost() ?? "");
  protected readonly refusal = signal("");

  protected readonly refused = computed<readonly Refused[]>(() => {
    const byMachine = new Map<string | undefined, RunEventRow[]>();
    for (const card of this.deliver.cards()) {
      if (card.state.kind !== "ok") continue;
      const events = byMachine.get(card.machine) ?? [];
      events.push(...card.state.status.events);
      byMachine.set(card.machine, events);
    }
    return [...byMachine]
      .filter(([, events]) => deniedOf(events).length > 0)
      .map(([machine, events]) => ({ machine, events }));
  });

  protected edit(event: Event): void {
    this.keptHost.set((event.target as HTMLInputElement).value || null);
    this.refusal.set("");
  }

  protected async add(event: Event): Promise<void> {
    event.preventDefault();
    const { host, reason } = checkHost(this.draft());
    if (host === undefined) return this.refusal.set(reason);
    if (this.hosts().some((h) => checkHost(h).host === host))
      return this.refusal.set(`${host} is in the list already.`);
    // A failed write leaves the input, for another try.
    if (await this.write([...this.hosts(), host])) this.keptHost.set(null);
  }

  protected remove(host: string): void {
    void this.write(this.hosts().filter((h) => h !== host));
  }

  private write(hosts: string[]): Promise<boolean> {
    return this.store.setSandbox({ ...this.store.settings().sandbox, hosts });
  }
}
