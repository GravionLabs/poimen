import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  ElementRef,
  computed,
  effect,
  inject,
  output,
  signal,
  untracked,
  viewChild,
} from "@angular/core";
import {
  HxButton,
  HxField,
  HxInput,
  HxList,
  HxListRow,
  HxToggleButton,
} from "@gravionlabs/helix-ui";
import {
  BOARD_LANES,
  LANE_TEXT,
  boardLanes,
  chipValues,
  filterLanes,
  filtering,
  staleLabel,
  type BoardCard,
  type BoardFilter,
} from "../core/agent-board";
import { AgentBoardFocus } from "../core/agent-board-focus";
import type { AgentBoardChips } from "../core/agent-board-chips";
import { UiState } from "../core/ui-state";
import { shortAge } from "../core/jump-palette";
import { SpacesStore } from "../core/spaces-store";

/**
 * The Agents tab (#1369): every agent terminal of this Mac and of the connected machines as a card
 * in the lanes Needs you, Working, Done and Idle. The lane comes from the status snapshots of the
 * servers (`boardLanes`), nothing is kept here.
 */
@Component({
  selector: "app-agent-board",
  imports: [HxButton, HxField, HxInput, HxList, HxListRow, HxToggleButton],
  templateUrl: "./agent-board.html",
  styleUrl: "./agent-board.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class AgentBoard {
  private readonly store = inject(SpacesStore);
  /** A card was chosen: open the tab of its pane. */
  readonly paneChosen = output<string>();

  private readonly ui = inject(UiState);
  private readonly focus = inject(AgentBoardFocus);
  private readonly search = viewChild<ElementRef<HTMLInputElement>>("search");

  /** Every card, before the search and the chips. */
  private readonly all = computed(() =>
    boardLanes(this.store.all(), {
      repos: this.store.repos(),
      pulls: this.store.pulls(),
    }),
  );
  protected readonly query = signal("");
  private readonly filter = computed<BoardFilter>(() => ({
    query: this.query(),
    ...this.ui.agentBoardChips(),
  }));
  protected readonly lanes = computed(() => filterLanes(this.all(), this.filter()));
  protected readonly filtered = computed(() => filtering(this.filter()));
  /** The chip groups: what the cards offer, with the chosen values (also those no card has now). */
  protected readonly chips = computed(() => {
    const chosen = this.ui.agentBoardChips();
    return (
      [
        {
          key: "spaces",
          label: "Space",
          values: chipValues(this.all(), "spaceName", chosen.spaces),
        },
        {
          key: "repos",
          label: "Repository",
          values: chipValues(this.all(), "repository", chosen.repos),
        },
        {
          key: "machines",
          label: "Machine",
          values: chipValues(this.all(), "machine", chosen.machines),
        },
      ] as const
    ).filter((g) => g.values.length > 0);
  });
  protected readonly columns = BOARD_LANES.map((id) => ({
    id,
    ...LANE_TEXT[id],
  }));
  private readonly now = signal(Date.now());

  constructor() {
    const timer = setInterval(() => this.now.set(Date.now()), 60_000);
    inject(DestroyRef).onDestroy(() => clearInterval(timer));
    // The shortcut of the view focuses the search, also when the tab was just opened.
    effect(() => {
      this.focus.asked();
      untracked(() => queueMicrotask(() => this.search()?.nativeElement.focus()));
    });
  }

  protected setQuery(event: Event): void {
    this.query.set((event.target as HTMLInputElement).value);
  }

  protected clearFilter(): void {
    this.query.set("");
    this.ui.setAgentBoardChips({ spaces: [], repos: [], machines: [] });
  }

  protected chipOn(key: keyof AgentBoardChips, value: string): boolean {
    return this.ui.agentBoardChips()[key].includes(value);
  }

  protected toggleChip(key: keyof AgentBoardChips, value: string): void {
    const chips = this.ui.agentBoardChips();
    const next = chips[key].includes(value)
      ? chips[key].filter((v) => v !== value)
      : [...chips[key], value];
    this.ui.setAgentBoardChips({ ...chips, [key]: next });
  }

  /** "no update for 12 min" for a Working or Needs you card the server marked silent. */
  protected stale(card: BoardCard): string {
    return staleLabel(card.silentSince, card.reportedAt, this.now());
  }

  /** The time since the card entered its lane, "3m"; empty when the server did not say. */
  protected age(card: BoardCard): string {
    return card.enteredAt ? shortAge(card.enteredAt, this.now()) : "";
  }
}
