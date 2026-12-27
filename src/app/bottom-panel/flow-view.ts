import {
  afterNextRender,
  ChangeDetectionStrategy,
  Component,
  computed,
  DestroyRef,
  EnvironmentInjector,
  inject,
  Injector,
  Input,
  output,
  signal,
  untracked,
  ViewChild,
  effect,
} from "@angular/core";
import {
  HxFlow,
  HxFlowNodeTemplate,
  type HxFlowConnection,
  type HxFlowNode,
  type HxFlowState,
} from "@gravionlabs/helix-flow";
import { HxButton, HxMessage, HxTooltip } from "@gravionlabs/helix-ui";
import { agentName } from "../core/backend";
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
import type { RunFlowInput } from "./run-events";
import { TokenTotalsService } from "../core/token-totals";
import { Subagents, formatDuration } from "../core/transcripts";
import { WorkerFollows } from "../core/worker-follows";
import { Icon } from "../ui/icon/icon";
import { flowKind } from "./flow-kinds";
import { FlowKeepView } from "./flow-keep-view";
import { FlowMinimap } from "./flow-minimap";
import { FlowNodeRole } from "./flow-node-role";
import { FlowNodeTokens } from "./flow-node-tokens";

/** A node of the flow as `hx-flow` takes it, with the node of the run or of the agent it draws. */
type FlowStep = HxFlowNode &
  ({ run: RunFlowNode; agent?: undefined } | { agent: FlowNode; run?: undefined });

/** `note` is left out where the state already says it: both are read out. */
function described(state: HxFlowState, text: string): { state: HxFlowState; note?: string } {
  return text === state ? { state } : { state, note: text };
}

function runStep(node: RunFlowNode): FlowStep {
  // A step that the next one closed has no tone, only the word `done`.
  const done = node.tone === "success" || (node.kind === "step" && node.label === "done");
  const state = node.running
    ? "current"
    : node.tone === "danger"
      ? "failed"
      : done
        ? "done"
        : "open";
  return {
    id: node.id,
    label: node.title,
    kind: node.kind,
    tone: flowKind(node.kind).tone,
    ...described(state, node.label),
    run: node,
  };
}

function agentStep(node: FlowNode): FlowStep {
  // A closed terminal keeps its last status; nothing says that it still runs.
  const state = node.status !== "running" ? node.status : node.closed ? "open" : "current";
  return {
    id: node.id,
    label: node.title,
    kind: node.kind,
    tone: flowKind(node.kind).tone,
    ...described(state, flowStatusText(node)),
    agent: node,
  };
}

/**
 * The watch of an expanded worker's transcript. `loading` until the backend first answers: it shows
 * no text, so a fast answer flashes nothing.
 */
type WorkerState = "loading" | "ready" | "waiting" | "failed";

/**
 * The Flow tab: the run of the agent as a graph (main agent, skill calls, subagents), drawn and laid
 * out by `hx-flow`. The graph is rebuilt from the transcripts; the view keeps zoom and pan.
 * For a script's run the graph is that of its events, and a worker with a session can be expanded
 * into the flow of that session (#1696).
 */
@Component({
  selector: "app-flow-view",
  imports: [
    FlowKeepView,
    FlowMinimap,
    FlowNodeRole,
    FlowNodeTokens,
    HxFlow,
    HxFlowNodeTemplate,
    Icon,
    HxButton,
    HxMessage,
    HxTooltip,
  ],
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
  protected readonly shownRun = signal<RunFlowInput | null>(null);
  @Input() set run(value: RunFlowInput | null) {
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

  protected readonly direction = this.ui.flowDirection;
  @ViewChild(FlowKeepView) private view?: FlowKeepView;
  private readonly injector = inject(Injector);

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
        agentName(node.session.harness),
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
  protected readonly steps = computed<FlowStep[]>(() => [
    ...(this.runGraph()?.nodes ?? []).map(runStep),
    ...this.graph().nodes.map(agentStep),
  ]);
  /** A line has the state of the node it leads to. */
  protected readonly connections = computed<HxFlowConnection[]>(() => {
    const states = new Map(this.steps().map((step) => [step.id, step.state]));
    return [...(this.runGraph()?.edges ?? []), ...this.graph().edges].map(({ from, to }) => ({
      from,
      to,
      state: states.get(to),
    }));
  });

  protected kindOf = flowKind;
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

  /** A worker's label is its role: the state is said beside it. */
  protected runStatus(node: RunFlowNode): string {
    if (node.kind !== "worker") return node.label;
    return `${node.label} · ${node.running ? "running" : "open"}`;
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

  /** A node was chosen by click, Enter or space; a node of a script's run opens nothing (`appFlowNodeRole`). */
  protected choose(step: FlowStep): void {
    if (step.agent) this.open(step.agent);
  }

  protected fit(): void {
    this.view?.fit();
  }

  protected toggleDirection(): void {
    this.ui.setFlowDirection(this.direction() === "LR" ? "TB" : "LR");
    // Positions change with the direction; refit once the nodes have moved.
    afterNextRender(() => this.view?.fit(false), { injector: this.injector });
  }

  protected zoomIn(): void {
    this.view?.zoomIn();
  }

  protected zoomOut(): void {
    this.view?.zoomOut();
  }
}
