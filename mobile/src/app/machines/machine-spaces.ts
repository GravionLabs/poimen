import { ChangeDetectionStrategy, Component, computed, Input, signal } from "@angular/core";
import { HxGroupedGroup, HxGroupedHeader } from "@gravionlabs/helix-app";
import { HxSkeleton, HxTag } from "@gravionlabs/helix-ui";
import { AgentActions } from "./agent-actions";
import { AgentStatus, EMPTY, Snapshot, spaceViews, Terminal } from "./machine-model";

type Severity = "warn" | "danger" | "info" | "success" | "secondary";

const AGENT: Record<AgentStatus, { label: string; severity: Severity }> = {
  blocked: { label: "Blocked", severity: "warn" },
  error: { label: "Error", severity: "danger" },
  working: { label: "Working", severity: "info" },
  done: { label: "Done", severity: "success" },
  idle: { label: "Idle", severity: "secondary" },
};

/** The words and severity of a terminal's state: its agent's status, or a shell's. */
export function terminalTag(terminal: Terminal): { label: string; severity: Severity } {
  if (terminal.agent) return AGENT[terminal.agent.status] ?? AGENT.idle;
  return { label: terminal.status === "exited" ? "Exited" : "Shell", severity: "secondary" };
}

/** The spaces of one machine with their terminals, agent status and last message. */
@Component({
  selector: "app-machine-spaces",
  imports: [AgentActions, HxGroupedGroup, HxGroupedHeader, HxSkeleton, HxTag],
  templateUrl: "./machine-spaces.html",
  styles: `
    :host {
      display: flex;
      flex-direction: column;
      gap: var(--h-space-3);
    }

    .space-name {
      margin: 0;
    }

    .terminal {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: var(--h-space-1) var(--h-space-2);
    }

    .terminal-name {
      flex: 1;
      min-width: 0;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }

    .message,
    .empty {
      flex-basis: 100%;
      margin: 0;
      color: var(--h-text-muted-color);
      font-size: var(--h-font-size-xs);
      overflow-wrap: anywhere;
    }

    app-agent-actions {
      flex-basis: 100%;
    }

    .grouped-card > .empty {
      font-size: var(--h-font-size-sm);
    }

    .loading {
      display: flex;
      flex-direction: column;
      gap: var(--h-space-2);
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class MachineSpaces {
  /** A decorator input (set into a signal): the specs run without the signal-input transform. */
  private readonly current = signal<Snapshot>(EMPTY);
  @Input({ required: true }) set snapshot(snapshot: Snapshot) {
    this.current.set(snapshot);
  }

  /** The machine of the snapshot; its agents get actions only while it is connected. */
  @Input() machineId = "";
  private readonly connected = signal(false);
  @Input() set live(live: boolean) {
    this.connected.set(live);
  }
  protected readonly isLive = this.connected.asReadonly();

  protected readonly loading = computed(
    () => this.current().spaces === null || this.current().terminals === null,
  );
  protected readonly views = computed(() => spaceViews(this.current()));
  protected readonly tag = terminalTag;
}
