import { DeniedHosts } from "../deliver/denied-hosts";
import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  computed,
  effect,
  inject,
  input,
  output,
  signal,
  untracked,
} from "@angular/core";
import { FlowView } from "../bottom-panel/flow-view";
import { ownRunFlow, runFlowInput, runsOfSpace } from "../bottom-panel/run-events";
import { flowSession, paneDir, transcriptEmptyText } from "../core/snapshot";
import { Deliver } from "../deliver/deliver";
import { SpacesStore } from "../core/spaces-store";
import { Machines } from "../core/machines";
import { Subagents } from "../core/transcripts";

/**
 * A flow editor tab: the agent run of one pane as a graph, or the pane's own script run
 * ({@link ownRunFlow}), bound to that pane whichever tab is active. It has its own
 * {@link Subagents} (its own backend watch), which stops with the tab.
 */
@Component({
  selector: "app-flow-tab",
  imports: [FlowView, DeniedHosts],
  providers: [Subagents],
  templateUrl: "./flow-tab.html",
  styles: `
    :host {
      flex: 1;
      display: flex;
      flex-direction: column;
      min-height: 0;
      font-size: var(--h-font-size-xs);
      background: var(--h-content-background);
    }

    .empty {
      margin: auto;
      max-width: 360px;
      text-align: center;
      color: var(--h-text-muted-color);
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class FlowTab {
  protected readonly subagents = inject(Subagents);
  private readonly store = inject(SpacesStore);
  /** The pane whose agent run the tab shows. */
  readonly paneId = input.required<string>();
  /** A subagent node was clicked: show its transcript. */
  readonly openAgent = output<string>();
  /** A started terminal's node was clicked: focus that terminal. */
  readonly paneChosen = output<string>();
  private readonly machines = inject(Machines);
  /** Why the machine of a remote pane cannot be asked for its transcripts (#698). */
  protected readonly paneBlock = computed(() => this.machines.blockedReason(this.paneId()));
  protected readonly emptyText = computed(() =>
    transcriptEmptyText(this.store.panes().get(this.paneId()), "The flow", this.paneBlock()),
  );

  /** Clock for the durations of running nodes. */
  protected readonly now = signal(Date.now());

  private readonly deliver = inject(Deliver);
  /** The pane's own run, when it is drawn instead of the agent's flow. */
  protected readonly flowRun = computed(() => {
    const pane = this.store.panes().get(this.paneId());
    if (!pane) return null;
    const cards = this.deliver.cards();
    const run = ownRunFlow(pane, runsOfSpace(cards, paneDir(pane), pane.machine), this.now());
    return run ? runFlowInput(run, cards, this.deliver.tokensOf()) : null;
  });

  protected readonly pane = computed(() => this.store.panes().get(this.paneId()));

  private readonly session = computed(() => {
    const pane = this.store.panes().get(this.paneId());
    return flowSession(pane);
  });

  constructor() {
    const timer = setInterval(() => this.now.set(Date.now()), 1000);
    inject(DestroyRef).onDestroy(() => clearInterval(timer));
    effect(() => {
      const paneId = this.paneId();
      const session = this.session();
      untracked(() => void this.subagents.follow(session ? paneId : null, session));
    });
  }
}
