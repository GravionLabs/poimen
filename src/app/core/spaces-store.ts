import { DestroyRef, Injectable, computed, inject, signal } from "@angular/core";
import { spaceAttentionRanks } from "./attention-rank";
import {
  applyStatus,
  buildSpaces,
  buildTree,
  type SpaceNode,
  NO_AGENT_RANK,
  orderSpaces,
  type SortKeys,
  paneDir,
  nextWaiting,
  waitingCount,
  type Terminal,
  type AgentStatus,
  type RepoInfo,
  type Snapshot,
  type WireSnapshot,
  toSnapshot,
  type BranchPull,
  mergeSnapshots,
} from "./snapshot";
import { type BackendEvent, type BackendInfo, type AppChannel } from "./backend";
import { SettingsStore, type SidebarSort } from "./settings";
import { TauriBridge, type Unlisten } from "./tauri";
import { UiState } from "./ui-state";
import { Attention } from "./attention";
import { SortSettle } from "./sort-settle";
import { keptCardIds } from "./card-marks";
import { RemoteSpaces } from "./remote-spaces";

/** Delay that collapses a burst of backend events into one re-read. */
export const REFRESH_DEBOUNCE_MS = 80;

/** Interval of the repo refresh (dirty state, ahead/behind) while the window is focused. */
export const REPOS_REFRESH_MS = 60_000;

/** `reconnecting`: the event watcher lost the server and retries; `unreachable`: a snapshot read failed. */
export type ConnectionState =
  | { state: "connected" }
  | { state: "reconnecting" | "unreachable"; reason: string };

/**
 * What `ensure_backend` found: `running` (already), `started`,
 * `outdated` (a poimen-server older than the bundled one runs), `incompatible` (one with another
 * protocol version runs) or `failed`. The last two are only reported; restarting is the user's call.
 */
export interface BackendStatus {
  state: "running" | "started" | "outdated" | "incompatible" | "failed";
  reason: string | null;
  /** Version of the running server (`outdated`, `incompatible`). */
  running?: string;
  /** Version poimen bundles (`outdated`). */
  bundled?: string;
  /** Protocol version of the running server (`incompatible`). */
  protocol?: number;
}

/** Whether the window has focus; false outside a browser. */
const windowFocused = (): boolean => typeof document !== "undefined" && document.hasFocus();

const EMPTY: Snapshot = { spaces: [], tabs: [], terminals: [] };

/**
 * The spaces, tabs and terminals of the backend as poimen shows them. The backend owns the state:
 * the snapshot is re-read from it, events only invalidate it. `terminal.agent_status_changed` is
 * applied right away so the status dots react without waiting for the re-read.
 */
@Injectable({ providedIn: "root" })
export class SpacesStore {
  private readonly bridge = inject(TauriBridge);
  private readonly ui = inject(UiState, { optional: true });
  private readonly remote = inject(RemoteSpaces, { optional: true });
  private readonly settings = inject(SettingsStore, { optional: true });
  private readonly attention = inject(Attention, { optional: true });

  private readonly _snapshot = signal<Snapshot>(EMPTY);
  private readonly _connectionError = signal<string | null>(null);
  private readonly _watchLost = signal(false);
  private readonly _repos = signal<ReadonlyMap<string, RepoInfo>>(new Map());
  private readonly _pulls = signal<ReadonlyMap<string, BranchPull>>(new Map());

  private readonly _loaded = signal(false);
  private readonly _info = signal<BackendInfo | null>(null);
  private readonly _appVersion = signal<string | null>(null);
  private readonly _awake = signal(false);
  private readonly _appChannel = signal<AppChannel>("stable");
  private readonly _appUpdates = signal(true);
  private readonly _backend = signal<BackendStatus | null>(null);
  private readonly _losses = signal(0);
  /** An event watcher connection was seen (the first may happen before the app listens). */
  private connectedOnce = false;
  /** `backend` holds the failure of an automatic start, which a connection ends. */
  private recoveryFailed = false;

  /**
   * Combines a pane's status with what poimen knows besides the hook (running agent-events runs
   * it started, `Deliver.paneStatus`); identity until set.
   */
  private readonly statusOf = signal<(terminalId: string, hook: AgentStatus) => AgentStatus>(
    (_id, hook) => hook,
  );
  /** The snapshot with the effective status on every terminal; what all views read. */
  readonly snapshot = computed(() => {
    const raw = this._snapshot();
    const statusOf = this.statusOf();
    let changed = false;
    const terminals = raw.terminals.map((t) => {
      const status = statusOf(t.terminal_id, t.agent_status);
      if (status === t.agent_status) return t;
      changed = true;
      return { ...t, agent_status: status };
    });
    return changed ? { ...raw, terminals } : raw;
  });
  /**
   * This Mac's snapshot with the spaces of the machines (#280) after it, their ids qualified by
   * the machine name. Attention, notifications, the dock badge and the tab bar read this; the
   * space tree and every space command work on `snapshot`.
   */
  readonly all = computed(() =>
    mergeSnapshots(this.snapshot(), this.remote ? [this.remote.snapshot()] : []),
  );
  /** Whether a snapshot was read from the server at least once (before that the snapshot is empty). */
  readonly loaded = this._loaded.asReadonly();
  /** Version and protocol of the running server; `null` when unreachable or too old. Read once per connection. */
  readonly info = this._info.asReadonly();
  /** The last result of starting the server; `null` before the first one. */
  readonly backend = this._backend.asReadonly();
  /** How often the connection to the local server ended, counted after the first connection. */
  readonly losses = this._losses.asReadonly();
  /** Why the server could not be started; `null` when it ran or started. */
  readonly startFailure = computed(() => {
    const b = this._backend();
    return b?.state === "failed" ? (b.reason ?? "poimen could not be started") : null;
  });
  /**
   * The one message for a disconnected server (start failed, reconnecting, unreachable); `null` while connected, even after a failed start. A failed start wins over the connection error it causes.
   */
  readonly disconnected = computed<string | null>(() => {
    const conn = this.connection();
    if (conn.state === "connected") return null;
    const name = "poimen";
    const failure = this.startFailure();
    if (failure !== null) return `${name} was not started: ${failure}`;
    const reason = conn.reason ? `: ${conn.reason}` : "";
    if (conn.state === "reconnecting") return `${name} connection lost, reconnecting${reason}`;
    return `${name} not reachable${reason}`;
  });
  /** The version of this poimen build. */
  readonly appVersion = this._appVersion.asReadonly();
  /** The release channel of this build: `rc` for the side-by-side "Poimen RC" app, else `stable`. */
  readonly appChannel = this._appChannel.asReadonly();
  /** Whether this build updates itself (`app_updates`); true until the backend says otherwise. */
  readonly appUpdates = this._appUpdates.asReadonly();
  /** The server holds a sleep inhibitor while agents work (`agents.keepAwake`, #987). */
  readonly awake = this._awake.asReadonly();
  /** Why the server is not reachable; `null` while connected. */
  readonly connectionError = this._connectionError.asReadonly();
  /** Branch and worktree flag per pane directory; poimen asks git. */
  readonly connection = computed<ConnectionState>(() => {
    const reason = this._connectionError();
    if (reason === null) return { state: "connected" };
    return { state: this._watchLost() ? "reconnecting" : "unreachable", reason };
  });
  readonly repos = this._repos.asReadonly();
  /** Pull request of the branch per pane directory (`branch_pulls`). */
  readonly pulls = this._pulls.asReadonly();
  /** The user's space order (ids); empty without UI state. Spaces outside it follow by number. */
  readonly spaceOrder = computed<readonly string[]>(() => this.ui?.spaceOrder() ?? []);
  /** The pinned local spaces (ids), shown first in every sort mode (#710). */
  readonly pinnedSpaces = computed<readonly string[]>(() => this.ui?.pinnedSpaces() ?? []);
  /** `sidebar.sort`: `manual` uses the user's order, `name` sorts alphabetically. */
  readonly sidebarSort = computed<SidebarSort>(
    () => this.settings?.settings().sidebarSort ?? "manual",
  );
  /** Attention rank per space as the statuses are now (only computed in `attention` mode). */
  private readonly liveRanks = computed<ReadonlyMap<string, number>>(() => {
    if (this.sidebarSort() !== "attention") return new Map();
    const all = this.all();
    const ranks = spaceAttentionRanks(all.terminals, this.attention?.unread() ?? new Set());
    return new Map(all.spaces.map((s) => [s.space_id, ranks.get(s.space_id) ?? NO_AGENT_RANK]));
  });
  /**
   * The ranks the tree is sorted by: `liveRanks`, held back while statuses still change (#712).
   * Evaluated lazily; the timer only asks it to look again once the settle time has passed.
   */
  private readonly settledRanks = computed<ReadonlyMap<string, number>>(() => {
    const live = this.liveRanks();
    const mode = this.sidebarSort();
    this.settleTick();
    clearTimeout(this.settleTimer);
    if (this.sortHeld()) return this.shownRanks;
    const result = this.settle.update(live, mode !== this.settleMode);
    this.settleMode = mode;
    this.shownRanks = result.keys;
    if (result.wait > 0) {
      this.settleTimer = setTimeout(() => this.settleTick.update((n) => n + 1), result.wait);
    }
    return result.keys;
  });
  private readonly settleTick = signal(0);
  private shownRanks: ReadonlyMap<string, number> = new Map();
  private readonly settle = new SortSettle<number>(() => Date.now());
  private settleTimer: ReturnType<typeof setTimeout> | undefined;
  private settleMode: SidebarSort | undefined;
  /** True while the pointer is pressed in the sidebar: the order does not change meanwhile. */
  private readonly sortHeld = signal(false);
  private readonly sortKeys = computed<SortKeys>(() => ({
    attention: this.settledRanks(),
    recent: this.ui?.recentSpaces(),
  }));

  /** Holds the order while the pointer is pressed on a row; releasing applies what waited. */
  holdSort(held: boolean): void {
    this.sortHeld.set(held);
  }

  /** The spaces in the user's order; every list, shortcut and neighbour lookup reads this. */
  readonly orderedSpaces = computed(() =>
    orderSpaces(
      this._snapshot().spaces,
      this.spaceOrder(),
      this.sidebarSort(),
      this.pinnedSpaces(),
      this.sortKeys(),
    ),
  );
  /** The user's tab order per space (ids); tabs outside it follow by number. */
  readonly tabOrder = computed<Readonly<Record<string, readonly string[]>>>(
    () => this.ui?.tabOrder() ?? {},
  );
  readonly tree = computed(() =>
    buildTree(
      this.snapshot(),
      this.spaceOrder(),
      this.tabOrder(),
      this.sidebarSort(),
      this.pinnedSpaces(),
      this.sortKeys(),
    ),
  );
  readonly spaces = computed(() =>
    buildSpaces(
      this.snapshot(),
      this._repos(),
      this._pulls(),
      this.spaceOrder(),
      this.tabOrder(),
      this.sidebarSort(),
      this.settings?.settings().sidebarGroupWorktrees ?? true,
      this.pinnedSpaces(),
      this.sortKeys(),
    ),
  );
  /** The spaces of one machine as a tree (`machine` set on every space), last known when offline. */
  remoteTree(machine: string) {
    return this.remoteTrees().get(machine) ?? [];
  }
  /** The spaces of one machine as sidebar rows (cards, #938): `remoteTree` with pane rows. */
  remoteSpaces(machine: string): SpaceNode[] {
    return this.remoteSpaceMap().get(machine) ?? [];
  }
  /** Every space, local and of the machines. */
  allSpaces(): SpaceNode[] {
    return [...this.spaces(), ...[...this.remoteSpaceMap().values()].flat()];
  }
  private readonly remoteSpaceMap = computed(() => {
    const snapshot = this.remote?.snapshot();
    const spaces = new Map<string, SpaceNode[]>();
    if (!snapshot) return spaces;
    const sort = this.sidebarSort() === "recent" ? "name" : this.sidebarSort();
    const nodes = buildSpaces(
      snapshot,
      new Map(),
      new Map(),
      [],
      {},
      sort,
      false,
      [],
      this.sortKeys(),
    );
    for (const node of nodes) {
      const name = node.workspace.machine!;
      spaces.set(name, [...(spaces.get(name) ?? []), node]);
    }
    return spaces;
  });
  private readonly remoteTrees = computed(() => {
    const snapshot = this.remote?.snapshot();
    if (!snapshot) return new Map<string, ReturnType<typeof buildTree>>();
    const trees = new Map<string, ReturnType<typeof buildTree>>();
    // Remote spaces have no manual order: server order, or by name in `name` mode. `attention`
    // applies, `recent` falls back to the name (focus times are of this Mac's spaces).
    const sort = this.sidebarSort() === "recent" ? "name" : this.sidebarSort();
    for (const node of buildTree(snapshot, [], {}, sort, [], this.sortKeys())) {
      const name = node.workspace.machine!;
      trees.set(name, [...(trees.get(name) ?? []), node]);
    }
    return trees;
  });
  readonly waiting = computed(() => waitingCount(this.all().terminals));
  readonly panes = computed(() => new Map(this.all().terminals.map((p) => [p.terminal_id, p])));

  /** Sets how a pane's hook status is combined with its runs; `App` wires `Deliver.paneStatus`. */
  setStatusOf(fn: (terminalId: string, hook: AgentStatus) => AgentStatus): void {
    this.statusOf.set(fn);
  }

  private refreshTimer: ReturnType<typeof setTimeout> | undefined;
  private refreshing = false;
  private refreshAgain = false;
  /** Callers waiting for the queued re-read. */
  private refreshWaiters: (() => void)[] = [];
  /**
   * The status events that arrived since the running read started. Its answer may be older than
   * they are, so they are applied to it again. `agent_status_since` cannot decide this: the event
   * carries none, and the end of a status a program reported brings an older one back.
   */
  private duringRead: ((snapshot: Snapshot) => Snapshot)[] = [];
  private unlisten: Promise<Unlisten> | undefined;
  private reposKey: string | undefined;
  private reposStale = false;
  /** Set until the first snapshot read of a backend session (start, reconnect, started server). */
  private freshSession = true;
  private readonly sessionListeners = new Set<(snapshot: Snapshot) => void>();

  constructor() {
    this.watchRepoTriggers();
    inject(DestroyRef).onDestroy(() => {
      clearTimeout(this.refreshTimer);
      clearTimeout(this.settleTimer);
      void this.unlisten?.then((stop) => stop());
    });
  }

  /** Subscribes to backend events and loads the first snapshot. Calling it again does nothing. */
  async start(): Promise<void> {
    if (this.unlisten) return;
    this.unlisten = this.bridge.listen<BackendEvent>("backend", (event) => this.handle(event));
    await this.unlisten;
    void this.readAppVersion();
    void this.readAppChannel();
    const started = this.ensureBackend(false);
    await this.refresh();
    await started;
  }

  /**
   * Starts the server when nothing answers (the backend checks the socket first), then re-reads the snapshot (at start only after a start). Runs at start and on Retry; one attempt, no loop.
   */
  async ensureBackend(retry = true): Promise<void> {
    try {
      const status = await this.bridge.invoke<BackendStatus | undefined>("ensure_backend");
      this._backend.set(status ?? null);
    } catch (err) {
      this._backend.set({ state: "failed", reason: String(err) });
    }
    // A server that was just started has its spaces back, but only the terminals it adopted.
    if (this._backend()?.state === "started") this.freshSession = true;
    // At start the first snapshot is already being read; only a started server needs another read.
    if (retry || this._backend()?.state === "started") {
      this._info.set(null);
      await this.refresh();
    }
  }

  /**
   * The server answers again after `recover_server`: takes its status and re-reads the snapshot.
   * Unlike `ensureBackend` it never starts one.
   */
  async recovered(status: BackendStatus): Promise<void> {
    this.recoveryFailed = false;
    this._backend.set(status);
    if (status.state === "started") this.freshSession = true;
    this._info.set(null);
    await this.refresh();
  }

  /** The automatic start failed or was held back: the sidebar shows `reason` with Retry. */
  recoveryStopped(reason: string): void {
    this.recoveryFailed = true;
    this._backend.set({ state: "failed", reason });
  }

  /** A server answered or a new loss began: the failure of an automatic start is over. */
  private endRecoveryFailure(): void {
    if (!this.recoveryFailed) return;
    this.recoveryFailed = false;
    this._backend.set({ state: "running", reason: null });
  }

  /**
   * Calls `listener` with the first snapshot read of every backend session: at start, after the
   * event watcher reconnected and after `ensure_backend` started the server. Returns the unsubscribe.
   */
  onSessionStart(listener: (snapshot: Snapshot) => void): () => void {
    this.sessionListeners.add(listener);
    return () => this.sessionListeners.delete(listener);
  }

  /** The next blocked pane after `activeId`, wrapping around. */
  nextWaiting(activeId: string | null): Terminal | undefined {
    return nextWaiting(this.all().terminals, activeId);
  }

  pane(paneId: string): Terminal | undefined {
    return this.panes().get(paneId);
  }

  /**
   * Re-reads the snapshot. A call during a running re-read queues exactly one more and resolves
   * once that one finished, so the caller sees a snapshot read after the call.
   */
  async refresh(): Promise<void> {
    if (this.refreshing) {
      this.refreshAgain = true;
      return new Promise<void>((resolve) => this.refreshWaiters.push(resolve));
    }
    this.refreshing = true;
    this.duringRead = [];
    try {
      const read = toSnapshot(await this.bridge.invoke<WireSnapshot>("snapshot"));
      const snapshot = this.duringRead.reduce((s, apply) => apply(s), read);
      this._snapshot.set(snapshot);
      // Closed spaces leave the stored order (not on an empty read, which may be transient).
      if (snapshot.spaces.length) {
        const ids = snapshot.spaces.map((s) => s.space_id);
        this.ui?.pruneSpaceOrder(ids);
        this.ui?.prunePinnedSpaces(ids);
        const remote = this.remote?.snapshot()?.spaces.map((s) => s.space_id) ?? [];
        this.ui?.pruneCollapsedCards(keptCardIds([...ids, ...remote], this.ui.collapsedCards()));
        this.ui?.pruneHiddenDetails(keptCardIds([...ids, ...remote], this.ui.hiddenDetails()));
        this.ui?.pruneRecentSpaces(ids);
        this.ui?.paneEditors.prune(snapshot.terminals.map((t) => t.terminal_id));
      }
      if (snapshot.spaces.length) {
        const alive = new Map<string, string[]>();
        for (const tab of snapshot.tabs) {
          alive.set(tab.space_id, [...(alive.get(tab.space_id) ?? []), tab.tab_id]);
        }
        this.ui?.pruneTabOrder(alive);
      }
      this._loaded.set(true);
      if (this.freshSession) {
        this.freshSession = false;
        for (const listener of this.sessionListeners) listener(snapshot);
      }
      if (!this._watchLost()) this._connectionError.set(null);
      if (!this._info()) await this.readInfo();
      void this.readRepos(snapshot);
    } catch (err) {
      this._watchLost.set(false);
      this._connectionError.set(String(err));
      this._info.set(null);
    } finally {
      this.refreshing = false;
      if (this.refreshAgain) {
        this.refreshAgain = false;
        const waiters = this.refreshWaiters;
        this.refreshWaiters = [];
        void this.refresh().finally(() => waiters.forEach((resolve) => resolve()));
      }
    }
  }

  private async readAppChannel(): Promise<void> {
    try {
      const channel = await this.bridge.invoke<string | undefined>("app_channel");
      this._appChannel.set(channel === "rc" ? "rc" : "stable");
    } catch {
      // stays stable
    }
    try {
      const updates = await this.bridge.invoke<boolean | undefined>("app_updates");
      this._appUpdates.set(updates !== false);
    } catch {
      // stays on
    }
  }

  private async readAppVersion(): Promise<void> {
    try {
      this._appVersion.set((await this.bridge.invoke<string | undefined>("app_version")) ?? null);
    } catch {
      // stays unknown
    }
  }

  /** Asks the server for its version; a failure leaves it unknown and raises no error. */
  private async readInfo(): Promise<void> {
    try {
      this._info.set(
        (await this.bridge.invoke<BackendInfo | null | undefined>("backend_info")) ?? null,
      );
    } catch {
      this._info.set(null);
    }
  }

  private readingRepos = false;
  /** The newest snapshot that arrived while git ran; only this one is read next. */
  private reposNext: Snapshot | undefined;

  /**
   * Reads the git state of `snapshot` on its own, so no snapshot read waits for git. One read runs
   * at a time.
   */
  private async readRepos(snapshot: Snapshot): Promise<void> {
    this.reposNext = snapshot;
    if (this.readingRepos) return;
    this.readingRepos = true;
    while (this.reposNext) {
      const next = this.reposNext;
      this.reposNext = undefined;
      await this.readReposOf(next);
    }
    this.readingRepos = false;
  }

  /** Looks up branch and worktree of the pane directories. A failure only leaves them blank. */
  private async readReposOf(snapshot: Snapshot): Promise<void> {
    const dirs = [
      ...new Set(
        [
          ...snapshot.spaces.map((s) => s.cwd),
          ...snapshot.spaces.flatMap((s) => (s.repos ?? []).map((r) => r.path)),
          ...snapshot.terminals.map(paneDir),
        ].filter((d): d is string => !!d),
      ),
    ];
    const key = dirs.join("\n");
    // Git runs when the pane set (its directories) changed or a trigger asked for it.
    if (!this.reposStale && key === this.reposKey) return;
    this.reposStale = false;
    try {
      const found = await this.bridge.invoke<Record<string, RepoInfo> | undefined>("repo_info", {
        dirs,
      });
      this._repos.set(new Map(Object.entries(found ?? {})));
      this.reposKey = key;
      void this.readPulls(dirs);
    } catch {
      // keep the previous values and try again at the next refresh
      this.reposKey = undefined;
    }
  }

  /**
   * Looks up the pull request of each directory's branch. It runs with the repo reads, so it has
   * the same triggers; the 30 s cache of the gh client keeps it from asking GitHub more often. A
   * failure keeps the previous values. Reads overlap (`refreshPulls`), so an answer counts only
   * while no newer read was started.
   */
  private async readPulls(dirs: string[]): Promise<void> {
    this.pullDirs = dirs;
    const read = ++this.pullRead;
    if (dirs.length === 0) return;
    try {
      const found = await this.bridge.invoke<Record<string, BranchPull> | undefined>(
        "branch_pulls",
        { dirs },
      );
      if (read !== this.pullRead) return;
      this._pulls.set(new Map(Object.entries(found ?? {})));
    } catch {
      // keep the previous values
    }
  }

  private pullDirs: string[] = [];
  /** Number of the newest pull request read. */
  private pullRead = 0;

  /** Reads the pull requests of the known directories again (#995: while checks are pending). */
  async refreshPulls(): Promise<void> {
    await this.readPulls(this.pullDirs);
  }

  /** Re-reads branch, dirty state and ahead/behind at the next snapshot read. */
  refreshRepos(): void {
    this.reposStale = true;
    this.scheduleRefresh();
  }

  /** Window focus and a 60 s timer (focused windows only) refresh the repos, never in the background. */
  private watchRepoTriggers(): void {
    if (typeof window === "undefined") return;
    const onFocus = () => this.refreshRepos();
    const timer = setInterval(() => {
      if (windowFocused()) this.refreshRepos();
    }, REPOS_REFRESH_MS);
    window.addEventListener("focus", onFocus);
    inject(DestroyRef).onDestroy(() => {
      clearInterval(timer);
      window.removeEventListener("focus", onFocus);
    });
  }

  private handle(event: BackendEvent): void {
    switch (event.kind) {
      case "poimen.connected":
        this.connectedOnce = true;
        this.endRecoveryFailure();
        this._watchLost.set(false);
        this._connectionError.set(null);
        break;
      case "poimen.disconnected":
        // A new loss says its own reason, not that of an earlier automatic start.
        this.endRecoveryFailure();
        this._watchLost.set(true);
        this._connectionError.set(event.data?.reason ?? "");
        this._info.set(null);
        // Whatever it held is its own business; a server that comes back says so on subscribe.
        this._awake.set(false);
        // The server may come back restarted: its spaces, and the terminals whose hosts it adopted.
        this.freshSession = true;
        if (this.connectedOnce || this._loaded()) this._losses.update((n) => n + 1);
        return;
      case "server.awake_changed":
        this._awake.set(event.data?.awake === true);
        return;
      case "terminal.agent_status_changed":
        if (event.data?.terminal_id && event.data.agent_status) {
          const data = event.data;
          const message = data.agent_message
            ? { text: data.agent_message, at: data.agent_message_at ?? Date.now() }
            : undefined;
          const apply = (s: Snapshot) =>
            applyStatus(s, data.terminal_id!, data.agent_status!, message, {
              progress: data.agent_progress,
              kind: data.agent_kind,
              tone: data.agent_tone,
              title: data.agent_title,
            });
          this._snapshot.update(apply);
          if (this.refreshing) this.duringRead.push(apply);
          const status = event.data.agent_status;
          // An agent that finished may have changed the working tree; skip it in the background.
          if ((status === "done" || status === "idle") && windowFocused()) {
            this.reposStale = true;
          }
        }
        break;
    }
    this.scheduleRefresh();
  }

  private scheduleRefresh(): void {
    clearTimeout(this.refreshTimer);
    this.refreshTimer = setTimeout(() => void this.refresh(), REFRESH_DEBOUNCE_MS);
  }
}
