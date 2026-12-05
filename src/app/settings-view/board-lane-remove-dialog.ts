import {
  ChangeDetectionStrategy,
  Component,
  EventEmitter,
  Input,
  Output,
  signal,
} from "@angular/core";
import { HxButton, HxField, HxSelect } from "@gravionlabs/helix-ui";
import type { BoardLane } from "../core/board-lanes";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";

/**
 * "Remove lane" of the board lanes page (#1604, ADR 0028): asks which lane takes the spaces of the
 * removed one (the first of the others by default).
 */
@Component({
  selector: "app-board-lane-remove-dialog",
  imports: [DialogShell, HxButton, HxField, HxSelect],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./board-lane-remove-dialog.html",
})
export class BoardLaneRemoveDialog {
  @Input({ required: true }) lane!: BoardLane;
  @Input({ required: true }) lanes: readonly BoardLane[] = [];
  /** Spaces that are moved. */
  @Input() count = 0;
  /** Spaces on a machine that cannot be written now; they keep their id. */
  @Input() kept = 0;
  @Output() readonly cancelled = new EventEmitter<void>();
  @Output() readonly confirmed = new EventEmitter<string>();

  private readonly picked = signal<string | null>(null);

  protected get others(): BoardLane[] {
    return this.lanes.filter((l) => l.id !== this.lane.id);
  }

  protected get options(): { label: string; value: string }[] {
    return this.others.map((l) => ({ label: l.name, value: l.id }));
  }

  /** The chosen lane; the first of the others until one is picked. */
  protected get target(): string {
    const id = this.picked();
    return this.others.some((l) => l.id === id) ? id! : (this.others[0]?.id ?? "");
  }

  protected get targetName(): string {
    return this.others.find((l) => l.id === this.target)?.name ?? "";
  }

  protected pick(value: string | null): void {
    this.picked.set(value);
  }

  protected confirm(): void {
    if (this.target !== "") this.confirmed.emit(this.target);
  }
}
