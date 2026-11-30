import { ChangeDetectionStrategy, Component, Input, computed, signal } from "@angular/core";
import { HxTable } from "@gravionlabs/helix-ui";
import type { Table } from "./csv";

/** A CSV or TSV file as a table (#1334): a sticky header row and one width per column. */
@Component({
  selector: "app-csv-view",
  imports: [HxTable],
  templateUrl: "./csv-view.html",
  styles: `
    :host {
      display: flex;
      flex-direction: column;
      min-height: 0;
      min-width: 0;
    }
    .hx-table-scroll {
      flex: 1;
      min-height: 0;
      font-size: var(--h-font-size-sm);
    }
    table {
      table-layout: fixed;
    }
    .empty {
      padding: var(--h-space-3);
      text-align: center;
      color: var(--h-text-muted-color);
    }
    th,
    td {
      vertical-align: top;
      white-space: pre-wrap;
      overflow-wrap: anywhere;
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class CsvView {
  protected readonly shown = signal<Table | null>(null);
  /** A decorator input: the specs run without Angular's compiler transform. */
  @Input({ required: true }) set table(value: Table) {
    this.shown.set(value);
  }

  protected readonly width = computed(
    () => this.shown()?.widths.reduce((sum, width) => sum + width, 0) ?? 0,
  );
}
