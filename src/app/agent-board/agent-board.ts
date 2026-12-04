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
import { AgentSeen } from "../core/agent-seen";
import { SpacesStore } from "../core/spaces-store";
import { AgentTerminalDialog } from "./agent-terminal-dialog";

/**
 * The Agents tab (#1369): every agent terminal of this Mac and of the connected machines as a card
 * in the lanes Needs you, Working, Done and Idle. The lane comes from the status snapshots of the
 * servers (`boardLanes`), nothing is kept here.
 */
@Component({
  selector: "app-agent-board",
  imports: [HxList, HxListRow, AgentTerminalDialog],
  templateUrl: "./agent-board.html",
  styleUrl: "./agent-board.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class AgentBoard {
  private readonly store = inject(SpacesStore);
  private readonly seen = inject(AgentSeen);
  /** "Open tab" of the preview: open the tab of the pane; the board stays as it was. */
  readonly paneChosen = output<string>();
  /** The pane whose live terminal the dialog shows. */
  protected readonly previewId = signal<string | null>(null);
  /** The pane of the preview from the snapshot; none once the terminal is gone. */
  protected readonly preview = computed(() => {
    const id = this.previewId();
    return id ? (this.store.all().terminals.find((t) => t.terminal_id === id) ?? null) : null;
  });

  protected readonly lanes = computed(() => boardLanes(this.store.all()));
  protected readonly columns = BOARD_LANES.map((id) => ({ id, ...LANE_TEXT[id] }));
  private readonly now = signal(Date.now());

  constructor() {
    const timer = setInterval(() => this.now.set(Date.now()), 60_000);
    inject(DestroyRef).onDestroy(() => clearInterval(timer));
  }

  /** A card was chosen: show its terminal and count it as seen. */
  protected open(paneId: string): void {
    this.previewId.set(paneId);
    this.seen.acknowledge(this.preview() ?? undefined);
  }

  /** The dialog's "Open tab": close the preview and open the tab. */
  protected openTab(paneId: string): void {
    this.previewId.set(null);
    this.paneChosen.emit(paneId);
  }

  /** The time since the card entered its lane, "3m"; empty when the server did not say. */
  protected age(card: BoardCard): string {
    return card.enteredAt ? shortAge(card.enteredAt, this.now()) : "";
  }
}
