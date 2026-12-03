import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  computed,
  inject,
  output,
  signal,
} from "@angular/core";
import { HxList, HxListRow } from "@gravionlabs/helix-ui";
import { BOARD_LANES, LANE_TEXT, boardLanes, type BoardCard } from "../core/agent-board";
import { shortAge } from "../core/jump-palette";
import { SpacesStore } from "../core/spaces-store";

/**
 * The Agents tab (#1369): every agent terminal of this Mac and of the connected machines as a card
 * in the lanes Needs you, Working, Done and Idle. The lane comes from the status snapshots of the
 * servers (`boardLanes`), nothing is kept here.
 */
@Component({
  selector: "app-agent-board",
  imports: [HxList, HxListRow],
  templateUrl: "./agent-board.html",
  styleUrl: "./agent-board.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class AgentBoard {
  private readonly store = inject(SpacesStore);
  /** A card was chosen: open the tab of its pane. */
  readonly paneChosen = output<string>();

  protected readonly lanes = computed(() => boardLanes(this.store.all()));
  protected readonly columns = BOARD_LANES.map((id) => ({ id, ...LANE_TEXT[id] }));
  private readonly now = signal(Date.now());

  constructor() {
    const timer = setInterval(() => this.now.set(Date.now()), 60_000);
    inject(DestroyRef).onDestroy(() => clearInterval(timer));
  }

  /** The time since the card entered its lane, "3m"; empty when the server did not say. */
  protected age(card: BoardCard): string {
    return card.enteredAt ? shortAge(card.enteredAt, this.now()) : "";
  }
}
