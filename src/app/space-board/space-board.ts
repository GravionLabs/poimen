import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  Injector,
  afterNextRender,
  computed,
  inject,
  signal,
} from "@angular/core";
import { HxButton, HxField, HxInput, HxTooltip } from "@gravionlabs/helix-ui";
import { SpaceBoardMove } from "../core/space-board-move";
import { beforeOf, laneCards, suggestedLane, type SpaceCard } from "../core/space-board";
import type { BoardLane } from "../core/board-lanes";
import { Machines } from "../core/machines";
import { prChip, prTooltip } from "../sidebar/pr-chip";
import { Icon } from "../ui/icon/icon";
import { ContextMenu } from "../ui/context-menu/context-menu";
import { type MenuGroup } from "../ui/context-menu/menu-model";

/**
 * The Board tab (#1603, ADR 0028): every space of this Mac and of the connected machines as a card
 * in the lanes of `spaces.board.lanes[]`. The status is the user's and the server's; the view keeps
 * only the filter, the card being dragged and an open menu. A card moves by drag, by its menu, by
 * Alt+Arrow keys or by the palette, and all of them call {@link SpaceBoardMove.move}.
 */
@Component({
  selector: "app-space-board",
  imports: [HxButton, HxField, HxInput, HxTooltip, Icon, ContextMenu],
  templateUrl: "./space-board.html",
  styleUrl: "./space-board.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class SpaceBoard {
  protected readonly board = inject(SpaceBoardMove);
  private readonly machines = inject(Machines, { optional: true });
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);
  private readonly injector = inject(Injector);

  protected readonly query = signal("");
  /** The key of the card being dragged; it stays shown even when the filter would hide it. */
  protected readonly held = signal<string | null>(null);
  protected readonly overLane = signal<string | null>(null);
  protected readonly menu = signal<{ x: number; y: number; card: SpaceCard } | null>(null);

  /** Every lane is there, filtered or not: a lane is always a drop target. */
  protected readonly columns = computed(() => {
    const cards = laneCards(this.board.cards(), this.board.placement(), this.query(), this.held());
    return this.board.lanes().map((lane) => ({ lane, cards: cards.get(lane.id) ?? [] }));
  });

  protected readonly menuGroups = computed<MenuGroup[]>(() => {
    const card = this.menu()?.card;
    if (!card) return [];
    const current = this.board.laneOf(card);
    const blocked = this.board.blockedReason(card);
    return [
      {
        id: "move",
        label: "Move to…",
        items: this.board.lanes().map((lane) => ({
          id: lane.id,
          label: lane.name,
          checked: lane.id === current,
          ...(blocked ? { disabled: blocked } : {}),
        })),
      },
    ];
  });

  protected setQuery(event: Event): void {
    this.query.set((event.target as HTMLInputElement).value);
  }

  /** Why a card cannot be dragged (a tooltip); empty when it can. */
  protected reason(card: SpaceCard): string {
    return this.board.blockedReason(card) ?? "";
  }

  /** An offline machine's card is dimmed. */
  protected offline(card: SpaceCard): boolean {
    return !!card.machine && this.machines?.blockedReason(card.spaceId) != null;
  }

  protected suggestion(card: SpaceCard): BoardLane | undefined {
    return suggestedLane(card, this.board.laneOf(card), this.board.lanes());
  }

  protected dragStart(event: DragEvent, card: SpaceCard): void {
    if (this.board.blockedReason(card)) return void event.preventDefault();
    event.dataTransfer?.setData("text/plain", card.key);
    if (event.dataTransfer) event.dataTransfer.effectAllowed = "move";
    this.held.set(card.key);
  }

  protected dragEnd(): void {
    this.held.set(null);
    this.overLane.set(null);
  }

  protected dragOver(event: DragEvent, lane: string): void {
    if (this.held() === null) return;
    event.preventDefault();
    this.overLane.set(lane);
  }

  /** A drop on a card ranks the dragged one before it (`index`); on the lane, at its end. */
  protected drop(event: DragEvent, lane: string, index?: number): void {
    event.preventDefault();
    event.stopPropagation();
    const held = this.held();
    this.dragEnd();
    const card = this.board.cards().find((c) => c.key === held);
    if (!card) return;
    const inLane = this.columns().find((c) => c.lane.id === lane)?.cards ?? [];
    void this.move(card, lane, beforeOf(inLane, index ?? inLane.length, card));
  }

  protected openMenu(event: MouseEvent, card: SpaceCard): void {
    event.preventDefault();
    this.menu.set({ x: event.clientX, y: event.clientY, card });
  }

  protected openMenuAt(button: HTMLElement, card: SpaceCard): void {
    const box = button.getBoundingClientRect();
    this.menu.set({ x: box.left, y: box.bottom, card });
  }

  protected pick(lane: string): void {
    const card = this.menu()?.card;
    this.menu.set(null);
    if (card) void this.move(card, lane);
  }

  /**
   * Alt+Left/Right: the previous or next lane; Alt+Up/Down: one place up or down in the lane;
   * Shift+F10 or the Menu key: the card menu.
   */
  protected key(event: KeyboardEvent, card: SpaceCard, target: HTMLElement): void {
    if (event.key === "ContextMenu" || (event.key === "F10" && event.shiftKey)) {
      event.preventDefault();
      return this.openMenuAt(target, card);
    }
    if (!event.altKey || !event.key.startsWith("Arrow")) return;
    event.preventDefault();
    const columns = this.columns();
    const at = columns.findIndex((c) => c.cards.some((x) => x.key === card.key));
    if (at < 0) return;
    if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
      const next = columns[at + (event.key === "ArrowLeft" ? -1 : 1)];
      if (next) void this.move(card, next.lane.id);
      return;
    }
    const cards = columns[at]!.cards;
    const index = cards.findIndex((x) => x.key === card.key);
    const to = event.key === "ArrowUp" ? index - 1 : index + 2;
    if (to < 0 || to > cards.length) return;
    void this.move(card, columns[at]!.lane.id, beforeOf(cards, to, card));
  }

  /** The one call of the view into the service; the focus stays with the card that moved. */
  protected async move(card: SpaceCard, lane: string, before?: SpaceCard): Promise<void> {
    await this.board.move(card, lane, before);
    afterNextRender(
      () =>
        // Not a selector: the key holds U+0000, which CSS turns into U+FFFD.
        Array.from(this.host.nativeElement.querySelectorAll<HTMLElement>("[data-key]"))
          .find((el) => el.getAttribute("data-key") === card.key)
          ?.focus(),
      { injector: this.injector },
    );
  }

  protected readonly prChip = prChip;
  protected readonly prTooltip = prTooltip;
}
