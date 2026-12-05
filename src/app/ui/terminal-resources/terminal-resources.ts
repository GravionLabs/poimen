import { DatePipe } from "@angular/common";
import {
  ChangeDetectionStrategy,
  Component,
  Input,
  inject,
  signal,
  ViewChild,
} from "@angular/core";
import { HxButton, HxPopover, HxTooltip } from "@gravionlabs/helix-ui";
import {
  cpuLabel,
  isUnknownMethod,
  type ResourcePeak,
  type TerminalProcess,
  type TerminalResourcesResult,
} from "../../core/terminal-resources";
import { TauriBridge } from "../../core/tauri";
import { memoryText } from "../../sidebar/spaces";

/** A last peak of a terminal: its label, value, time and the largest processes then. */
export interface PeakRow {
  label: string;
  value: string;
  at: number;
  processes: TerminalProcess[];
}

/** The peak rows of a terminal's resources: memory and CPU, each only when it has a peak. */
export function peakRows(resources: TerminalResourcesResult): PeakRow[] {
  const row = (label: string, value: string, peak: ResourcePeak | null | undefined): PeakRow[] =>
    peak ? [{ label, value, at: peak.at_ms, processes: peak.processes }] : [];
  const { memory_peak: memory, cpu_peak: cpu } = resources;
  return [
    ...row(
      "Memory peak",
      `${memoryText(memory?.memory_bytes)} ${memory?.memory_kind.toUpperCase()}`,
      memory,
    ),
    ...row("CPU peak", cpu ? cpuLabel(cpu.cpu_percent) : "", cpu),
  ];
}

/**
 * The memory or CPU value of a terminal row as a button that opens a small popover (#1611): the
 * processes of the terminal's tree and its last peak with the time and the largest processes.
 * Both are read when it opens. A server too old to answer (`unknown_method`) leaves the value
 * as plain text from then on, and a value that is absent shows nothing.
 */
@Component({
  selector: "app-terminal-resources",
  imports: [DatePipe, HxButton, HxPopover, HxTooltip],
  templateUrl: "./terminal-resources.html",
  styles: `
    :host {
      display: contents;
    }
    .open {
      min-height: 0;
      height: auto;
      padding: 0;
      font: inherit;
    }
    /* The look of the sidebar text tokens, which the card styles do not reach in here. */
    .text {
      min-width: 0;
      overflow: hidden;
      color: var(--h-text-muted-color);
      font-size: var(--h-font-size-xs);
      font-style: italic;
      line-height: 14px;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    :host-context(.row.active) .text {
      color: var(--h-text-color);
    }
    :host-context(.chips) .text {
      height: 16px;
      padding: 0 calc(var(--h-space-1) * 1.5);
      border-radius: 8px;
      background: color-mix(in srgb, var(--h-text-muted-color) 18%, transparent);
      font-style: normal;
      line-height: 16px;
    }
    .dim {
      opacity: 0.7;
    }
    h4 {
      margin: 0 0 var(--h-space-1);
      font-size: inherit;
    }
    .when,
    .note {
      font-weight: normal;
      opacity: 0.8;
    }
    table {
      border-collapse: collapse;
    }
    td {
      padding: 0 var(--h-space-2) 0 0;
    }
    .num {
      text-align: right;
      font-variant-numeric: tabular-nums;
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class TerminalResources {
  /** The shown value (`340 MB`, `12%`). */
  @Input({ required: true }) text!: string;
  /** The terminal, qualified with its machine for a remote one. */
  @Input({ required: true }) terminalId!: string;
  @Input() tip = "";
  @Input() dim = false;
  @Input() tabbable = false;
  @ViewChild("pop") private pop?: HxPopover;

  private readonly bridge = inject(TauriBridge);
  protected readonly unsupported = signal(false);
  protected readonly loaded = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly processes = signal<TerminalProcess[]>([]);
  protected readonly peaks = signal<PeakRow[]>([]);

  protected mem(p: TerminalProcess): string {
    return `${memoryText(p.memory_bytes)} ${p.memory_kind.toUpperCase()}`;
  }

  protected cpu(p: TerminalProcess): string {
    return cpuLabel(p.cpu_percent);
  }

  protected async toggle(event: Event): Promise<void> {
    event.stopPropagation();
    if (this.pop?.open()) {
      this.pop.hide();
      return;
    }
    this.pop?.show(event);
    await this.load();
  }

  /** Reads the processes and the peaks; the list is read on every open. */
  private async load(): Promise<void> {
    this.error.set(null);
    this.loaded.set(false);
    try {
      const processes = await this.bridge.invoke<TerminalProcess[]>("terminal_processes", {
        terminalId: this.terminalId,
      });
      this.processes.set(processes);
    } catch (err) {
      if (isUnknownMethod(err)) {
        this.pop?.hide(false);
        this.unsupported.set(true);
      } else {
        this.error.set(String(err));
      }
      return;
    }
    try {
      const resources = await this.bridge.invoke<TerminalResourcesResult>("terminal_resources", {
        terminalId: this.terminalId,
      });
      this.peaks.set(peakRows(resources));
    } catch {
      // The list is useful without the peak (an older server has the list, not the peak).
      this.peaks.set([]);
    }
    this.loaded.set(true);
  }
}
