import { HxButton, HxCheckbox, HxField, HxInput, HxMessage, HxSelect } from "@gravionlabs/helix-ui";
import { ChangeDetectionStrategy, Component, computed, inject, signal } from "@angular/core";
import type { BoardLane, LaneSuggest } from "../core/board-lanes";
import {
  addLane,
  moveLane,
  recolorLane,
  removeLane,
  renameLane,
  setStartLane,
  suggestLane,
} from "../core/board-lanes-edit";
import { SettingsStore } from "../core/settings";
import { draftSlot } from "../core/editor-drafts";
import { SpaceBoardMove } from "../core/space-board-move";
import type { SpaceCard } from "../core/space-board";
import { BoardLaneRemoveDialog } from "./board-lane-remove-dialog";

const SUGGESTS = [
  { label: "No hint", value: "" },
  { label: "Pull request open", value: "pr_open" },
  { label: "Pull request draft", value: "pr_draft" },
  { label: "Pull request merged", value: "pr_merged" },
];

/**
 * Settings page "Board lanes": `spaces.board.lanes[]` (#1604, ADR 0028). Rename, recolor and
 * reorder change only the entry or the array; remove asks which lane takes the spaces and writes
 * their status before the entry goes. Every change writes only `spaces.board.lanes`.
 */
@Component({
  selector: "app-board-lanes-editor",
  imports: [HxButton, HxCheckbox, HxField, HxInput, HxMessage, HxSelect, BoardLaneRemoveDialog],
  templateUrl: "./board-lanes-editor.html",
  styleUrls: ["./editor-base.css", "./board-lanes-editor.css"],
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class BoardLanesEditor {
  private readonly store = inject(SettingsStore);
  private readonly move = inject(SpaceBoardMove);

  protected readonly suggests = SUGGESTS;
  protected readonly lanes = computed(() => this.store.settings().boardLanes);
  protected readonly warnings = computed(() =>
    this.store.settings().warnings.filter((w) => w.startsWith("spaces.board")),
  );
  protected readonly writeError = this.store.writeError;
  private readonly keptName = draftSlot<string>("board-lanes-editor");
  protected readonly newName = computed(() => this.keptName() ?? "");
  /** The lane the remove dialog is open for. */
  protected readonly removing = signal<BoardLane | null>(null);
  protected readonly moveError = signal<string | null>(null);

  /** The spaces of the removed lane that can be written now, and the ones that cannot. */
  protected readonly affected = computed(() => {
    const lane = this.removing();
    if (!lane) return { movable: [] as SpaceCard[], kept: 0 };
    const inLane = this.move.cards().filter((c) => c.status === lane.id);
    const movable = inLane.filter((c) => this.move.blockedReason(c) === null);
    return { movable, kept: inLane.length - movable.length };
  });

  protected save(lanes: BoardLane[]): Promise<boolean> {
    return this.store.write({ boardLanes: lanes }, "the board lanes", "set_board_lanes", { lanes });
  }

  protected rename(id: string, event: Event): void {
    const name = (event.target as HTMLInputElement).value.trim();
    const current = this.lanes().find((l) => l.id === id);
    if (!current || name === "" || name === current.name) {
      (event.target as HTMLInputElement).value = current?.name ?? "";
      return;
    }
    void this.save(renameLane(this.lanes(), id, name));
  }

  protected recolor(id: string, event: Event): void {
    void this.save(recolorLane(this.lanes(), id, (event.target as HTMLInputElement).value));
  }

  protected clearColor(id: string): void {
    void this.save(recolorLane(this.lanes(), id, null));
  }

  protected shift(id: string, delta: number): void {
    void this.save(moveLane(this.lanes(), id, delta));
  }

  protected setStart(id: string, event: Event): void {
    void this.save(setStartLane(this.lanes(), id, (event.target as HTMLInputElement).checked));
  }

  protected setSuggest(id: string, value: string | null): void {
    const suggest = SUGGESTS.some((s) => s.value === value && value)
      ? (value as LaneSuggest)
      : null;
    void this.save(suggestLane(this.lanes(), id, suggest));
  }

  protected setNewName(event: Event): void {
    this.keptName.set((event.target as HTMLInputElement).value || null);
  }

  protected async add(): Promise<void> {
    const name = this.newName().trim();
    if (name === "") return;
    if (await this.save(addLane(this.lanes(), name))) this.keptName.set(null);
  }

  protected askRemove(lane: BoardLane): void {
    this.moveError.set(null);
    this.removing.set(lane);
  }

  protected cancelRemove(): void {
    this.removing.set(null);
  }

  /**
   * Writes `target` as the status of each space of the lane, then deletes the entry. A failed
   * write keeps the entry, so no space is left with an id that matches no lane.
   */
  protected async confirmRemove(target: string): Promise<void> {
    const lane = this.removing();
    if (!lane) return;
    for (const card of this.affected().movable) {
      if (!(await this.move.move(card, target))) {
        this.moveError.set(`${card.name} could not be moved; ${lane.name} was not removed.`);
        this.removing.set(null);
        return;
      }
    }
    await this.save(removeLane(this.lanes(), lane.id));
    this.removing.set(null);
  }
}
