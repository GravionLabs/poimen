import {
  ChangeDetectionStrategy,
  Component,
  computed,
  DestroyRef,
  EnvironmentInjector,
  inject,
  Input,
  output,
  signal,
  untracked,
  viewChild,
  effect,
} from "@angular/core";
import {
  EFConnectableSide,
  FCanvasComponent,
  FFlowModule,
  FZoomDirective,
  provideFFlow,
} from "@foblex/flow";
import { HxButton, HxMessage, HxTooltip } from "@gravionlabs/helix-ui";
import { flowAgentName } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { UiState } from "../core/ui-state";
import {
  buildFlowGraph,
  flowDuration,
  flowStatusText,
  flowTooltip,
  sameStarted,
  startedTerminals,
  withStartedTerminals,
  type FlowNode,
  type StartedTerminal,
} from "../core/flow-graph";
import {
  buildRunFlow,
  runFlowDuration,
  underWorker,
  type RunFlowNode,
  type WorkerGraph,
} from "../core/run-flow";
import type { DeliverStatus } from "../deliver/deliver-status";
import { TokenTotalsService } from "../core/token-totals";
import { FLOW_NODE_HEIGHT, FLOW_NODE_WIDTH, layoutFlow } from "../core/flow-layout";
import { Subagents, formatDuration } from "../core/transcripts";
import { WorkerFollows } from "../core/worker-follows";
import { Icon } from "../ui/icon/icon";
import { FlowNodeTokens } from "./flow-node-tokens";

const FIT_PADDING = 24;

/**
 * The watch of an expanded worker's transcript. `loading` until the backend first answers: it shows
 * no text, so a fast answer flashes nothing.
 */
type WorkerState = "loading" | "ready" | "waiting" | "failed";

interface RunInput {
  status: DeliverStatus;
  root: string;
  tokens: string;
  remote?: boolean;
}

/**
 * The Flow tab: the run of the agent as a graph (main agent, skill calls, subagents), laid out
 * automatically. The graph is rebuilt from the transcripts; the canvas keeps zoom and pan.
 * For a script's run the graph is that of its events, and a worker with a session can be expanded
 * into the flow of that session (#1696).
 */
@Component({
  selector: "app-flow-view",
  imports: [FFlowModule, FlowNodeTokens, Icon, HxButton, HxMessage, HxTooltip],
  providers: [provideFFlow()],
  templateUrl: "./flow-view.html",
  styleUrl: "./flow-view.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class FlowView {
  private readonly subagents = inject(Subagents);
  private readonly store = inject(SpacesStore);
  private readonly ui = inject(UiState);
  private readonly tokenTotals = inject(TokenTotalsService);
  // Decorator inputs set into signals: the specs run without the signal-input transform.
  /** Clock for the durations of running nodes. */
  protected readonly clock = signal(Date.now());
  @Input({ required: true }) set now(value: number) {
    this.clock.set(value);
  }
  /**
   * A script's run (#1695): drawn instead of an agent's flow. `tokens` is the run's total text,
   * `remote` that its workers run on a machine.
   */
  protected readonly shownRun = signal<RunInput | null>(null);
  @Input() set run(value: RunInput | null) {
    this.shownRun.set(value);
  }
  /** A subagent node was clicked: show its transcript. */
  readonly openAgent = output<string>();

  /** A node of a started terminal was clicked: focus that terminal. */
  readonly paneChosen = output<string>();
  /** What was last seen of the terminals this agent started, so a closed one stays a node. */
  private readonly seen = signal<{
    paneId: string;
    list: readonly StartedTerminal[];
  }>({
    paneId: "",
    list: [],
  });

  protected readonly width = FLOW_NODE_WIDTH;
  protected readonly height = FLOW_NODE_HEIGHT;
  protected readonly direction = this.ui.flowDirection;
  protected readonly inSide = computed(() =>
    this.direction() === "LR" ? EFConnectableSide.LEFT : EFConnectableSide.TOP,
  );
  protected readonly outSide = computed(() =>
    this.direction() === "LR" ? EFConnectableSide.RIGHT : EFConnectableSide.BOTTOM,
  );
  private readonly canvas = viewChild(FCanvasComponent);
  private readonly zoom = viewChild(FZoomDirective);

  private readonly started = computed(() => {
    const paneId = this.subagents.paneId();
    if (!paneId) return [];
    return startedTerminals(
      paneId,
      this.store.all().terminals,
      this.tokenTotals.totals(),
      this.seen().paneId === paneId ? this.seen().list : [],
    );
  });

  /** The graph of the run, when one is shown; the agent graph stays unbuilt then. */
  protected readonly runGraph = computed(() => {
    const run = this.shownRun();
    return run ? buildRunFlow(run.status, run.root, this.clock(), run.tokens, run.remote) : null;
  });
  private readonly follows = new WorkerFollows(inject(EnvironmentInjector));
  /** The session graphs of the expanded workers, by node id. */
  protected readonly workers = computed(() => {
    const open = new Map<string, WorkerGraph & { state: WorkerState }>();
    for (const node of this.runGraph()?.nodes ?? []) {
      const subagents = node.session && this.follows.get(this.followKey(node));
      if (!node.session || !subagents) continue;
      const graph = buildFlowGraph(
        subagents.agents(),
        subagents.entries(),
        subagents.main(),
        node.session.harness === "copilot" ? "GitHub Copilot CLI" : "Claude Code",
      );
      const state = subagents.failed()
        ? "failed"
        : subagents.pending()
          ? "loading"
          : subagents.supported()
            ? "ready"
            : "waiting";
      open.set(node.id, { ...underWorker(node.id, graph), state });
    }
    return open;
  });
  protected readonly runNodes = computed(() => {
    const positions = this.positions();
    return (this.runGraph()?.nodes ?? []).map((node) => ({
      node,
      position: positions.get(node.id) ?? { x: 0, y: 0 },
    }));
  });

  protected readonly graph = computed(() => {
    if (this.shownRun()) {
      const open = [...this.workers().values()];
      return {
        nodes: open.flatMap((g) => g.nodes),
        edges: open.flatMap((g) => g.edges),
      };
    }
    return withStartedTerminals(
      buildFlowGraph(
        this.subagents.agents(),
        this.subagents.entries(),
        this.subagents.main(),
        flowAgentName(this.store.panes().get(this.subagents.paneId() ?? "")),
      ),
      this.started(),
    );
  });
  protected readonly edges = computed(() => [
    ...(this.runGraph()?.edges ?? []),
    ...this.graph().edges,
  ]);
  protected readonly positions = computed(() =>
    layoutFlow(
      {
        nodes: [...(this.runGraph()?.nodes ?? []), ...this.graph().nodes],
        edges: this.edges(),
      },
      this.direction(),
    ),
  );
  protected readonly nodes = computed(() => {
    const positions = this.positions();
    return this.graph().nodes.map((node) => ({
      node,
      position: positions.get(node.id) ?? { x: 0, y: 0 },
    }));
  });

  protected tooltip = flowTooltip;
  protected statusText = flowStatusText;

  constructor() {
    inject(DestroyRef).onDestroy(() => this.follows.clear());
    // A worker that is no longer shown (another run, an agent's flow) is not followed.
    effect(() => {
      const keys = new Set(
        (this.runGraph()?.nodes ?? []).filter((n) => n.session).map((n) => this.followKey(n)),
      );
      untracked(() => this.follows.keep(keys));
    });
    // Remember the started terminals; a pane change starts again.
    effect(() => {
      const started = this.started();
      const paneId = this.subagents.paneId() ?? "";
      // Only a change is remembered: `started` reads `seen`, so setting an equal list again would
      // run this effect for ever.
      untracked(() => {
        const seen = this.seen();
        if (seen.paneId !== paneId || !sameStarted(seen.list, started))
          this.seen.set({ paneId, list: started });
      });
    });
  }

  /** Node ids repeat across runs; the session makes the key of a watch its own. */
  private followKey(node: RunFlowNode): string {
    return `${this.shownRun()?.status.run}/${node.id}/${node.session?.id}`;
  }

  protected expanded(node: RunFlowNode): boolean {
    return this.workers().has(node.id);
  }

  /** Follows the session of a worker, or stops following it. */
  protected toggleWorker(node: RunFlowNode): void {
    if (node.session) this.follows.toggle(this.followKey(node), node.session);
  }

  protected expandLabel(node: RunFlowNode): string {
    return `${this.expanded(node) ? "Hide" : "Show"} session of ${node.title}`;
  }

  /** Starts the failed watch of an expanded worker again. */
  protected retryWorker(node: RunFlowNode): void {
    if (node.session) this.follows.retry(this.followKey(node), node.session);
  }

  protected runDuration(node: RunFlowNode): string {
    const ms = runFlowDuration(node, this.clock());
    return ms === null ? "" : formatDuration(ms);
  }

  protected duration(node: FlowNode): string {
    const ms = flowDuration(node, this.clock());
    return ms === null ? "" : formatDuration(ms);
  }

  protected isLink(node: FlowNode): boolean {
    return node.agentId !== null || (node.terminalId !== null && !node.closed);
  }

  protected open(node: FlowNode): void {
    if (node.agentId) this.openAgent.emit(node.agentId);
    else if (node.terminalId && !node.closed) this.paneChosen.emit(node.terminalId);
  }

  protected onKey(event: KeyboardEvent, node: FlowNode): void {
    if (event.key !== "Enter" && event.key !== " ") return;
    event.preventDefault();
    this.open(node);
  }

  protected fit(animated = true): void {
    // Never zoom in past 100%: a lone main node would fill the panel.
    this.canvas()?.fitToScreen({ x: FIT_PADDING, y: FIT_PADDING }, animated, true, 1);
  }

  protected toggleDirection(): void {
    this.ui.setFlowDirection(this.direction() === "LR" ? "TB" : "LR");
    // Positions change with the direction; refit once the nodes have moved.
    setTimeout(() => this.fit(false));
  }

  protected zoomIn(): void {
    this.zoom()?.zoomIn();
  }

  protected zoomOut(): void {
    this.zoom()?.zoomOut();
  }
}
