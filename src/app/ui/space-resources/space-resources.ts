import { DatePipe } from "@angular/common";
import {
  ChangeDetectionStrategy,
  Component,
  Input,
  inject,
  signal,
  ViewChild,
} from "@angular/core";
import { HxPopover } from "@gravionlabs/helix-ui";
import {
  cpuLabel,
  isUnknownMethod,
  type TerminalProcess,
  type TerminalResourcesResult,
} from "../../core/terminal-resources";
import { TauriBridge } from "../../core/tauri";
import { memoryText } from "../../sidebar/spaces";
import { peakRows, type PeakRow } from "../terminal-resources/terminal-resources";

/** One terminal of the overview: its name, processes and last peaks, or why they are missing. */
interface Section {
  id: string;
  label: string;
  processes: TerminalProcess[];
  peaks: PeakRow[];
  error: string | null;
}

/**
 * The process overview of a whole space (#1692): one section per terminal, in the order of the
 * card's rows, with the processes and the last peaks of #1611, and the total of the space on top.
 * The card's header button and its memory and CPU chips open it with {@link toggle}; the lists are
 * read on every open. The popover closes on Escape and a click outside, and the focus returns to
 * the control that opened it.
 */
@Component({
  selector: "app-space-resources",
  imports: [DatePipe, HxPopover],
  templateUrl: "./space-resources.html",
  styles: `
    :host {
      display: contents;
    }
    h4,
    h5 {
      margin: 0 0 var(--h-space-1);
      font-size: inherit;
    }
    h5 {
      margin-top: var(--h-space-2);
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
export class SpaceResources {
  @Input({ required: true }) label!: string;
  /** The terminals of the space in the order of its rows; an id of a remote one carries its machine. */
  @Input({ required: true }) terminals: { id: string; label: string }[] = [];
  /** The total of the space (`340 MB · 12% CPU`). */
  @Input() total = "";
  @ViewChild("pop") private pop?: HxPopover;

  private readonly bridge = inject(TauriBridge);
  protected readonly loaded = signal(false);
  protected readonly sections = signal<Section[]>([]);

  protected mem(p: TerminalProcess): string {
    return `${memoryText(p.memory_bytes)} ${p.memory_kind.toUpperCase()}`;
  }

  protected cpu(p: TerminalProcess): string {
    return cpuLabel(p.cpu_percent);
  }

  /** Opens the overview at the control of the event, or closes it when it is open. */
  async toggle(event: Event): Promise<void> {
    event.stopPropagation();
    if (this.pop?.open()) {
      this.pop.hide();
      return;
    }
    this.pop?.show(event);
    await this.load();
  }

  private async load(): Promise<void> {
    this.loaded.set(false);
    this.sections.set(await Promise.all(this.terminals.map((t) => this.read(t))));
    this.loaded.set(true);
  }

  private async read(t: { id: string; label: string }): Promise<Section> {
    const section: Section = { id: t.id, label: t.label, processes: [], peaks: [], error: null };
    try {
      section.processes = await this.bridge.invoke<TerminalProcess[]>("terminal_processes", {
        terminalId: t.id,
      });
    } catch (err) {
      section.error = isUnknownMethod(err) ? "Not supported by this server." : String(err);
      return section;
    }
    try {
      const resources = await this.bridge.invoke<TerminalResourcesResult>("terminal_resources", {
        terminalId: t.id,
      });
      section.peaks = peakRows(resources);
    } catch {
      // The list is useful without the peak.
    }
    return section;
  }
}
