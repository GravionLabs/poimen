import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  computed,
  effect,
  inject,
  output,
  signal,
  untracked,
} from "@angular/core";
import { HxList, HxListRow, HxTooltip } from "@gravionlabs/helix-ui";
import {
  BOARD_LANES,
  LANE_TEXT,
  boardLanes,
  cardDetails,
  laneOf,
  type BoardCard,
} from "../core/agent-board";
import { AgentGlance } from "../core/agent-glance";
import { shortAge } from "../core/jump-palette";
import { flowSession } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { Icon } from "../ui/icon/icon";
import { prChip, prTooltip } from "../sidebar/pr-chip";

/**
 * The Agents tab (#1369): every agent terminal of this Mac and of the connected machines as a card
 * in the lanes Needs you, Working, Done and Idle. The lane comes from the status snapshots of the
 * servers (`boardLanes`), nothing is kept here.
 */
@Component({
  selector: "app-agent-board",
  imports: [HxList, HxListRow, HxTooltip, Icon],
  providers: [AgentGlance],
  templateUrl: "./agent-board.html",
  styleUrl: "./agent-board.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class AgentBoard {
  private readonly store = inject(SpacesStore);
  /** A card was chosen: open the tab of its pane. */
  readonly paneChosen = output<string>();

  private readonly glance = inject(AgentGlance);

  protected readonly lanes = computed(() =>
    boardLanes(this.store.all(), cardDetails(this.store.spaces()), this.glance.glances()),
  );
  protected readonly columns = BOARD_LANES.map((id) => ({ id, ...LANE_TEXT[id] }));
  private readonly now = signal(Date.now());

  constructor() {
    // The transcripts of the agents on the board are followed while it is open (#1370).
    effect(() => {
      const targets = this.store.all().terminals.flatMap((pane) => {
        const session = laneOf(pane) ? flowSession(pane) : null;
        return session ? [{ paneId: pane.terminal_id, session }] : [];
      });
      untracked(() => this.glance.watch(targets));
    });
    const timer = setInterval(() => this.now.set(Date.now()), 60_000);
    inject(DestroyRef).onDestroy(() => clearInterval(timer));
  }

  /** The time since the card entered its lane, "3m"; empty when the server did not say. */
  protected age(card: BoardCard): string {
    return card.enteredAt ? shortAge(card.enteredAt, this.now()) : "";
  }

  protected readonly prChip = prChip;
  protected readonly prTooltip = prTooltip;
}
