import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  computed,
  effect,
  inject,
  ElementRef,
  output,
  viewChild,
  signal,
  untracked,
} from "@angular/core";
import {
  HxButton,
  HxField,
  HxInput,
  HxList,
  HxListItem,
  HxListRow,
  HxListRowAction,
  HxMessage,
  HxTag,
  HxToggleButton,
  HxTooltip,
} from "@gravionlabs/helix-ui";
import {
  BOARD_LANES,
  LANE_TEXT,
  boardLanes,
  cardDetails,
  chipValues,
  cloudCards,
  filterLanes,
  filtering,
  staleLabel,
  withCloudCards,
  type BoardFilter,
  laneOf,
  type BoardCard,
  type CloudCard,
} from "../core/agent-board";
import { AgentAnswers } from "../core/agent-answers";
import { choiceLabel, type AgentQuestion } from "../core/agent-question";
import { AgentGlance } from "../core/agent-glance";
import { AgentBoardFocus } from "../core/agent-board-focus";
import type { AgentBoardChips } from "../core/agent-board-chips";
import { UiState } from "../core/ui-state";
import { shortAge } from "../core/jump-palette";
import { AgentSeen } from "../core/agent-seen";
import { flowSession } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { CloudRuns } from "../deliver/cloud-runs";
import { isGithubUrl } from "../github/pulls";
import { Icon } from "../ui/icon/icon";
import { delayedBusy } from "../ui/loading/delayed";
import { prChip, prTooltip } from "../sidebar/pr-chip";
import { AgentTerminalDialog } from "./agent-terminal-dialog";

/**
 * The Agents tab (#1369): every agent terminal of this Mac and of the connected machines as a card
 * in the lanes Needs you, Working, Done and Idle. The lane comes from the status snapshots of the
 * servers (`boardLanes`), nothing is kept here. The gh-aw runs on GitHub Actions that `CloudRuns`
 * reads are cards too (`cloudCards`); they open the run in the browser.
 */
@Component({
  selector: "app-agent-board",
  imports: [
    HxButton,
    HxField,
    HxInput,
    HxList,
    HxListItem,
    HxListRow,
    HxListRowAction,
    HxMessage,
    HxTag,
    HxToggleButton,
    HxTooltip,
    Icon,
    AgentTerminalDialog,
  ],
  providers: [AgentGlance],
  templateUrl: "./agent-board.html",
  styleUrl: "./agent-board.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class AgentBoard {
  private readonly store = inject(SpacesStore);
  private readonly seen = inject(AgentSeen);
  private readonly cloud = inject(CloudRuns);
  private readonly bridge = inject(TauriBridge);
  /** "Open tab" of the preview: open the tab of the pane; the board stays as it was. */
  readonly paneChosen = output<string>();
  /** The pane whose live terminal the dialog shows. */
  protected readonly previewId = signal<string | null>(null);
  /** The pane of the preview from the snapshot; none once the terminal is gone. */
  protected readonly preview = computed(() => {
    const id = this.previewId();
    return id ? (this.store.all().terminals.find((t) => t.terminal_id === id) ?? null) : null;
  });

  private readonly glance = inject(AgentGlance);
  protected readonly answers = inject(AgentAnswers);
  /** An answer takes so long (a machine) that its button shows it. */
  protected readonly slowAnswer = delayedBusy(() => this.answers.busy());

  private readonly ui = inject(UiState);
  private readonly focus = inject(AgentBoardFocus);
  private readonly search = viewChild<ElementRef<HTMLInputElement>>("search");

  private readonly panes = computed(() =>
    boardLanes(this.store.all(), cardDetails(this.store.spaces()), this.glance.glances()),
  );
  private readonly now = signal(Date.now());
  /** Every card, before the search and the chips. */
  private readonly all = computed(() =>
    withCloudCards(this.panes(), cloudCards(this.cloud.repos(), this.store.spaces(), this.now())),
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
  protected readonly columns = BOARD_LANES.map((id) => ({ id, ...LANE_TEXT[id] }));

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

  /** A card was chosen: show its terminal and count it as seen. */
  protected open(paneId: string): void {
    this.previewId.set(paneId);
    this.seen.acknowledge(this.preview() ?? undefined);
  }

  /** The question of the card with its choices as buttons; none once it was answered. */
  protected asksOf(card: BoardCard): AgentQuestion[] {
    return card.ask && !this.answers.closed(card.paneId, card.ask.id) ? [card.ask] : [];
  }

  /** Answers the question. Its buttons go away with it, so the focus moves to the card. */
  protected answer(card: BoardCard, ask: AgentQuestion, choice: string, row: HTMLElement): void {
    row.focus();
    void this.answers.answer(card.paneId, ask, choice);
  }

  /** A cloud card has no terminal: it opens its Actions run. */
  protected openRun(card: CloudCard): void {
    if (isGithubUrl(card.url)) void this.bridge.openUrl(card.url);
  }

  /** The dialog's "Open tab": close the preview and open the tab. */
  protected openTab(paneId: string): void {
    this.previewId.set(null);
    this.paneChosen.emit(paneId);
  }

  /** The time since the card entered its lane, "3m"; empty when the server did not say. */
  protected age(card: BoardCard | CloudCard): string {
    return card.enteredAt ? shortAge(card.enteredAt, this.now()) : "";
  }

  protected readonly choiceLabel = choiceLabel;
  protected readonly prChip = prChip;
  protected readonly prTooltip = prTooltip;
}
