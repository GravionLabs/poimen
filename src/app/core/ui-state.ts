import { Injectable, InjectionToken, inject, signal, type WritableSignal } from "@angular/core";
import { cleanChips, NO_CHIPS, type AgentBoardChips } from "./agent-board-chips";
import { idLists, withMark } from "./card-marks";
import {
  clampEventColumn,
  EVENT_COLUMN_DEFAULTS,
  parseEventColumns,
  type EventColumn,
} from "./event-columns";
import { EXPANDED_RUNS_LIMIT, parseIssueNumbers, parseKeys, withKey } from "./key-sets";
import { PaneEditorLayouts, parsePaneEditors, type StoredPaneEditor } from "./pane-editor-layouts";
import { parseLineComments, type CommentSet } from "./line-comments-state";
import { parseOnboarding, setupDue, type OnboardingState } from "./onboarding-state";
import { SpacePanelState, parseSpacePanel, type StoredSpacePanel } from "./space-panel-state";

export const SIDEBAR_MIN_WIDTH = 180;
export const SIDEBAR_MAX_WIDTH = 480;
export const SIDEBAR_DEFAULT_WIDTH = 260;
export const ZOOM_LIMIT = 20;
export const DEFAULT_VIEW = "spaces";
export const UI_STATE_KEY = "poimen.ui-state";
export const PANEL_MIN_HEIGHT = 80;
export const PANEL_MAX_HEIGHT = 900;
export const PANEL_DEFAULT_HEIGHT = 260;
/** Tabs of the bottom panel: subagent transcripts (Output) and the run as a graph (Flow). */
export const PANEL_TABS = ["output", "flow", "events", "log"] as const;
export const DEFAULT_PANEL_TAB = "output";
/** How many spaces keep a focus time. */
export const RECENT_SPACES_LIMIT = 200;
/** How many run command palette entries are remembered as "Recent". */
export const RECENT_COMMANDS_LIMIT = 5;

/** Minimal slice of `Storage`, so tests can inject a fake. */
export interface UiStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

/** Where UI state lives: the webview's local storage (poimen's own, not the user settings file). */
export const UI_STORAGE = new InjectionToken<UiStorage | null>("UI_STORAGE", {
  providedIn: "root",
  factory: () => {
    try {
      return typeof localStorage === "undefined" ? null : localStorage;
    } catch {
      return null;
    }
  },
});

export { EXPANDED_RUNS_LIMIT };
export { parseLineComments, type CommentSet, type LineComment } from "./line-comments-state";

export type GithubPage = "inbox" | "pulls" | "issues" | "milestones";

export function isGithubPage(value: unknown): value is GithubPage {
  return value === "inbox" || value === "pulls" || value === "issues" || value === "milestones";
}

/** How the Changes tab compares the two versions of a changed image (#1332). */
export type ImageDiffMode = "split" | "swipe" | "onion";

export interface LayoutState {
  sidebarWidth: number;
  sidebarCollapsed: boolean;
  /** The editor area (tabs, groups); validated by `EditorTabs`, absent when never stored. */
  editor?: unknown;
  /** The view shown in the sidebar (an id of `SIDEBAR_VIEW_IDS`). */
  activeView: string;
  /** Paths of the explorer folders that are expanded. */
  expandedDirs: string[];
  /** Legacy: plugin panes poimen opened; read once so their tabs can be dropped, never written. */
  pluginPanes?: Record<string, string>;
  /** The bottom panel below the editor area: shown, its height and its selected tab. */
  panelOpen: boolean;
  panelHeight: number;
  panelTab: string;
  /** The space panel on the right; absent when never stored. */
  spacePanel?: StoredSpacePanel;
  /** The pane editors by pane id: their root, file tabs, folders and scroll positions (#1407). */
  paneEditors?: Record<string, StoredPaneEditor>;
  /** Keys of the last command palette entries run, newest first. */
  recentCommands?: string[];
  /** The user's order of the spaces (`space_id`s); spaces not listed follow by number. */
  spaceOrder?: string[];
  /** Pinned spaces (`space_id`s), shown first in the tree in every sort mode. */
  pinnedSpaces?: string[];
  /** Spaces whose card is collapsed to its header, or hides its details line (`cards` layout). */
  collapsedCards?: string[];
  hiddenDetails?: string[];
  /** When the user last focused each space (`space_id` to epoch ms), for `sidebar.sort: recent`. */
  recentSpaces?: Record<string, number>;
  /** The user's order of the tabs (`tab_id`s) per `space_id`; tabs not listed follow by number. */
  tabOrder?: Record<string, string[]>;
  /** How the Changes tab shows a diff: `inline` (unified) or `split` (side by side). */
  changesLayout?: string;
  /** The Changes tab shows every changed file in one scrolling diff (#1322). */
  changesAll?: boolean;
  /** How the Changes tab compares a changed image; side by side when absent. */
  imageDiffMode?: ImageDiffMode;
  /** Layout direction of the Flow tab: `TB` (top to bottom); left to right when absent. */
  flowDirection?: string;
  /** Widths in px of the resizable columns of the Events tab; absent ones use the defaults. */
  eventColumns?: Partial<Record<EventColumn, number>>;
  /** Review comments of the Changes tab per worktree, kept until sent to the agent. */
  lineComments?: Record<string, CommentSet>;
  /** Per repository (`owner/name`), the numbers of the collapsed nodes of the GitHub issue tree. */
  collapsedIssues?: Record<string, number[]>;
  /** Per repository root, the subject group whose events the Events tab merges (#780). */
  eventsAll?: Record<string, string>;
  /** Per repository directory, the machine a task was last started on (absent: this Mac). */
  taskMachine?: Record<string, string>;
  /** The selected sub-page of the GitHub tab (`pulls`, `issues` or `milestones`). */
  githubPage?: string;
  githubShowEmpty?: boolean; // the GitHub tab also lists repositories without matches
  agentBoardChips?: AgentBoardChips;
  /** The page selected in the settings view (an id of its category list); may no longer exist. */
  settingsPage?: string;
  /** Ids of the collapsed groups of the settings category tree. */
  settingsCollapsed?: string[];
  /** Keys of the expanded subject groups of the Runs view (collapsed is the default). */
  expandedRunGroups?: string[];
  /** Keys of the expanded timeline lines (runs) of the Runs view. */
  expandedRuns?: string[];
  /** Keys (`owner/repo#title`) of the expanded milestones of the Runs overview (#585). */
  expandedMilestones?: string[];
  /** The repositories (`owner/name`) whose groups of the GitHub views are collapsed (#1829). */
  collapsedRepos?: string[];
  /** The user answered "Not now" to the offer to install the agent hooks of the poimen backend. */
  hooksOfferDismissed?: boolean;
  /** Agents whose hooks were seen installed; a dismissed offer returns when one goes missing. */
  hooksSeen?: string[];
  /** The first-start defaults (`spaces.layout`, default space template) were written once. */
  defaultsSeeded?: boolean;
  /** The sidebar's empty "Machines" heading (#861) is hidden by the user. */
  machinesHidden?: boolean;
  /** The first-run setup (ADR 0022). */
  onboarding?: OnboardingState;
}

export function clampPanelHeight(height: number): number {
  if (!Number.isFinite(height)) return PANEL_DEFAULT_HEIGHT;
  return Math.min(PANEL_MAX_HEIGHT, Math.max(PANEL_MIN_HEIGHT, Math.round(height)));
}

export function clampSidebarWidth(width: number): number {
  if (!Number.isFinite(width)) return SIDEBAR_DEFAULT_WIDTH;
  return Math.min(SIDEBAR_MAX_WIDTH, Math.max(SIDEBAR_MIN_WIDTH, Math.round(width)));
}

/** Reads stored layout JSON; anything missing or malformed falls back to the defaults. */
export function parseLayout(raw: string | null): LayoutState {
  const state: LayoutState = {
    sidebarWidth: SIDEBAR_DEFAULT_WIDTH,
    sidebarCollapsed: false,
    activeView: DEFAULT_VIEW,
    expandedDirs: [],
    panelOpen: false,
    panelHeight: PANEL_DEFAULT_HEIGHT,
    panelTab: DEFAULT_PANEL_TAB,
  };
  if (!raw) return state;
  try {
    const data: unknown = JSON.parse(raw);
    if (typeof data !== "object" || data === null) return state;
    const {
      sidebarWidth,
      sidebarCollapsed,
      editor,
      activeView,
      expandedDirs,
      pluginPanes,
      panelOpen,
      panelHeight,
      panelTab,
      recentCommands,
      spaceOrder,
      pinnedSpaces,
      collapsedCards,
      hiddenDetails,
      recentSpaces,
      tabOrder,
      taskMachine,
      eventsAll,
      changesLayout,
      changesAll,
      imageDiffMode,
      flowDirection,
      eventColumns,
      lineComments,
      collapsedIssues,
      githubPage,
      githubShowEmpty,
      agentBoardChips,
      settingsPage,
      settingsCollapsed,
      expandedRunGroups,
      expandedRuns,
      expandedMilestones,
      collapsedRepos,
      hooksOfferDismissed,
      hooksSeen,
      defaultsSeeded,
      machinesHidden,
      onboarding,
      spacePanel,
      paneEditors,
    } = data as Record<string, unknown>;
    const setup = parseOnboarding(onboarding);
    if (setup) state.onboarding = setup;
    const side = parseSpacePanel(spacePanel);
    if (side) state.spacePanel = side;
    const panes = parsePaneEditors(paneEditors);
    if (panes) state.paneEditors = panes;
    const runGroups = parseKeys(expandedRunGroups);
    if (runGroups) state.expandedRunGroups = runGroups;
    const runs = parseKeys(expandedRuns);
    if (runs) state.expandedRuns = runs;
    const milestones = parseKeys(expandedMilestones);
    if (milestones) state.expandedMilestones = milestones;
    const comments = parseLineComments(lineComments);
    if (Object.keys(comments).length) state.lineComments = comments;
    if (changesLayout === "inline" || changesLayout === "split")
      state.changesLayout = changesLayout;
    if (changesAll === true) state.changesAll = true;
    if (imageDiffMode === "swipe" || imageDiffMode === "onion") state.imageDiffMode = imageDiffMode;
    if (flowDirection === "TB" || flowDirection === "LR") state.flowDirection = flowDirection;
    const columns = parseEventColumns(eventColumns);
    if (columns) state.eventColumns = columns;
    const issues = parseIssueNumbers(collapsedIssues);
    if (issues) state.collapsedIssues = issues;
    const repos = parseKeys(collapsedRepos);
    if (repos) state.collapsedRepos = repos;
    if (typeof settingsPage === "string" && settingsPage) state.settingsPage = settingsPage;
    if (taskMachine && typeof taskMachine === "object" && !Array.isArray(taskMachine)) {
      const clean = Object.fromEntries(
        Object.entries(taskMachine).filter(([, m]) => typeof m === "string" && m),
      );
      if (Object.keys(clean).length) state.taskMachine = clean;
    }
    if (eventsAll && typeof eventsAll === "object" && !Array.isArray(eventsAll)) {
      const clean = Object.fromEntries(
        Object.entries(eventsAll).filter(([, k]) => typeof k === "string" && k),
      );
      if (Object.keys(clean).length) state.eventsAll = clean;
    }
    if (isGithubPage(githubPage)) state.githubPage = githubPage;
    if (githubShowEmpty === true) state.githubShowEmpty = true;
    Object.assign(state, { agentBoardChips: cleanChips(agentBoardChips) });
    if (hooksOfferDismissed === true) state.hooksOfferDismissed = true;
    if (defaultsSeeded === true) state.defaultsSeeded = true;
    if (machinesHidden === true) state.machinesHidden = true;
    if (Array.isArray(hooksSeen)) {
      const seen = hooksSeen.filter((d): d is string => typeof d === "string" && d !== "");
      if (seen.length) state.hooksSeen = [...new Set(seen)];
    }
    if (Array.isArray(settingsCollapsed)) {
      const ids = settingsCollapsed.filter((d): d is string => typeof d === "string" && d !== "");
      if (ids.length) state.settingsCollapsed = [...new Set(ids)];
    }
    if (typeof sidebarWidth === "number") state.sidebarWidth = clampSidebarWidth(sidebarWidth);
    if (typeof sidebarCollapsed === "boolean") state.sidebarCollapsed = sidebarCollapsed;
    if (typeof activeView === "string" && activeView) state.activeView = activeView;
    if (Array.isArray(expandedDirs)) {
      state.expandedDirs = expandedDirs.filter((d): d is string => typeof d === "string");
    }
    if (typeof pluginPanes === "object" && pluginPanes !== null && !Array.isArray(pluginPanes)) {
      state.pluginPanes = Object.fromEntries(
        Object.entries(pluginPanes).filter(
          (e): e is [string, string] => typeof e[1] === "string" && e[1] !== "",
        ),
      );
    }
    if (typeof panelOpen === "boolean") state.panelOpen = panelOpen;
    if (typeof panelHeight === "number") state.panelHeight = clampPanelHeight(panelHeight);
    if (typeof panelTab === "string" && (PANEL_TABS as readonly string[]).includes(panelTab)) {
      state.panelTab = panelTab;
    }
    if (Array.isArray(recentCommands)) {
      const keys = recentCommands.filter((k): k is string => typeof k === "string" && k !== "");
      state.recentCommands = [...new Set(keys)].slice(0, RECENT_COMMANDS_LIMIT);
    }
    Object.assign(state, idLists({ spaceOrder, pinnedSpaces, collapsedCards, hiddenDetails }));
    if (recentSpaces && typeof recentSpaces === "object" && !Array.isArray(recentSpaces)) {
      const times = Object.entries(recentSpaces).filter(
        (e): e is [string, number] => e[0] !== "" && typeof e[1] === "number" && e[1] >= 0,
      );
      const newest = times.sort((a, b) => b[1] - a[1]).slice(0, RECENT_SPACES_LIMIT);
      if (newest.length) state.recentSpaces = Object.fromEntries(newest);
    }
    if (tabOrder && typeof tabOrder === "object" && !Array.isArray(tabOrder)) {
      const clean: Record<string, string[]> = {};
      for (const [space, list] of Object.entries(tabOrder)) {
        if (!space || !Array.isArray(list)) continue;
        const tabs = list.filter((k): k is string => typeof k === "string" && k !== "");
        if (tabs.length) clean[space] = [...new Set(tabs)];
      }
      if (Object.keys(clean).length) state.tabOrder = clean;
    }
    if (editor !== undefined) state.editor = editor;
  } catch {
    // corrupt state: use defaults
  }
  return state;
}

/** Window layout that survives restarts. UI state only; pane state stays with herdr. */
@Injectable({ providedIn: "root" })
export class UiState {
  private readonly storage = inject(UI_STORAGE);
  private readonly initial = parseLayout(this.read());

  readonly sidebarWidth = signal(this.initial.sidebarWidth);
  readonly sidebarCollapsed = signal(this.initial.sidebarCollapsed);
  readonly activeView = signal(this.initial.activeView);
  readonly expandedDirs = signal<ReadonlySet<string>>(new Set(this.initial.expandedDirs));
  /** Ids of the panes the removed plugin integration opened as tabs; `EditorTabs` drops them on restore. */
  readonly legacyPluginPaneIds: ReadonlySet<string> = new Set(
    Object.keys(this.initial.pluginPanes ?? {}),
  );
  /** The bottom panel (Output) below the editor area. */
  readonly panelOpen = signal(this.initial.panelOpen);
  readonly panelHeight = signal(this.initial.panelHeight);
  readonly panelTab = signal(this.initial.panelTab);
  readonly spacePanel = new SpacePanelState(this.initial.spacePanel, () => this.save());
  readonly paneEditors = new PaneEditorLayouts(this.initial.paneEditors, () => this.save());
  /** Keys of the last command palette entries run, newest first (at most 5). */
  /** The user's space order (`space_id`s, persisted). */
  readonly spaceOrder = signal<readonly string[]>(this.initial.spaceOrder ?? []);
  readonly pinnedSpaces = signal<readonly string[]>(this.initial.pinnedSpaces ?? []);
  /** Collapsed space cards of the `cards` sidebar layout (persisted, pruned for closed spaces). */
  readonly collapsedCards = signal<readonly string[]>(this.initial.collapsedCards ?? []);
  readonly hiddenDetails = signal<readonly string[]>(this.initial.hiddenDetails ?? []);
  /** When each space was last focused (epoch ms), newest 200 kept. */
  readonly recentSpaces = signal<Readonly<Record<string, number>>>(this.initial.recentSpaces ?? {});
  /** The user's tab order per space (`tab_id`s, persisted). */
  readonly tabOrder = signal<Readonly<Record<string, readonly string[]>>>(
    this.initial.tabOrder ?? {},
  );
  /** The machine a task was last started on per repository directory (persisted). */
  readonly taskMachine = signal<Readonly<Record<string, string>>>(this.initial.taskMachine ?? {});
  /** The subject group whose runs the Events tab shows together, per repository root. */
  readonly eventsAll = signal<Readonly<Record<string, string>>>(this.initial.eventsAll ?? {});
  readonly recentCommands = signal<readonly string[]>(this.initial.recentCommands ?? []);
  /** Collapsed nodes of the GitHub issue tree per repository (expanded is the default). */
  readonly collapsedIssues = signal<Readonly<Record<string, readonly number[]>>>(
    this.initial.collapsedIssues ?? {},
  );
  /** The filter chips of the agent board (space, repository, machine). */
  readonly agentBoardChips = signal<AgentBoardChips>(
    cleanChips(this.initial.agentBoardChips) ?? NO_CHIPS,
  );
  /** The selected sub-page of the GitHub tab. */
  readonly githubPage = signal<GithubPage>(
    isGithubPage(this.initial.githubPage) ? this.initial.githubPage : "inbox",
  );
  /** Whether the GitHub tab lists repositories without matches (hidden by default). */
  readonly githubShowEmpty = signal(this.initial.githubShowEmpty === true);
  /** How the Changes tab shows a diff (side by side by default). */
  readonly changesLayout = signal<"inline" | "split">(
    this.initial.changesLayout === "inline" ? "inline" : "split",
  );
  /** The Changes tab shows all changed files in one scroll (off by default). */
  readonly changesAll = signal(this.initial.changesAll === true);
  /** How the Changes tab compares a changed image (side by side by default). */
  readonly imageDiffMode = signal<ImageDiffMode>(this.initial.imageDiffMode ?? "split");
  /** Layout direction of the Flow tab (left to right by default). */
  readonly flowDirection = signal<"LR" | "TB">(this.initial.flowDirection === "TB" ? "TB" : "LR");
  /** Widths in px of the resizable columns of the Events tab. */
  readonly eventColumns = signal<Readonly<Record<EventColumn, number>>>({
    ...EVENT_COLUMN_DEFAULTS,
    ...this.initial.eventColumns,
  });
  /** Review comments of the Changes tab per worktree (pending until the agent got them). */
  readonly lineComments = signal<Readonly<Record<string, CommentSet>>>(
    this.initial.lineComments ?? {},
  );
  /** The selected page of the settings view; `null` until one is picked. */
  readonly settingsPage = signal<string | null>(this.initial.settingsPage ?? null);
  /** Collapsed groups of the settings category tree. */
  readonly settingsCollapsed = signal<ReadonlySet<string>>(
    new Set(this.initial.settingsCollapsed ?? []),
  );
  /** Expanded subject groups of the Runs view (persisted). */
  readonly expandedRunGroups = signal<ReadonlySet<string>>(
    new Set(this.initial.expandedRunGroups ?? []),
  );
  /** Expanded timeline lines of the Runs view (persisted). */
  readonly expandedRuns = signal<ReadonlySet<string>>(new Set(this.initial.expandedRuns ?? []));
  readonly expandedMilestones = signal<ReadonlySet<string>>(
    new Set(this.initial.expandedMilestones ?? []),
  );
  /** The repositories whose groups of the GitHub views are collapsed (#1829); expanded by default. */
  readonly collapsedRepos = signal<ReadonlySet<string>>(new Set(this.initial.collapsedRepos ?? []));
  /** Whether the hooks offer was declined; it is not shown again. */
  readonly hooksOfferDismissed = signal(this.initial.hooksOfferDismissed === true);
  /** Agents whose hooks were seen installed (persisted). */
  readonly hooksSeen = signal<readonly string[]>(this.initial.hooksSeen ?? []);

  /** The first-start defaults were written; they are not written again (even when deleted later). */
  readonly defaultsSeeded = signal(this.initial.defaultsSeeded === true);
  readonly machinesHidden = signal(this.initial.machinesHidden === true);
  readonly onboarding = signal(this.initial.onboarding);
  /** Whether setup opens by itself, decided from the state as loaded (before seeding). */
  readonly setupDue = setupDue(this.initial.onboarding, this.initial.defaultsSeeded === true);
  /** Terminal font size offset in points from the View > Zoom items; not persisted. */
  readonly zoom = signal(0);

  /** The stored editor area, read once at start; `EditorTabs` validates it. */
  readonly storedEditor: unknown = this.initial.editor;
  private editor: unknown = this.initial.editor;

  setSidebarWidth(width: number): void {
    this.sidebarWidth.set(clampSidebarWidth(width));
    this.save();
  }

  setChangesLayout(layout: "inline" | "split"): void {
    this.changesLayout.set(layout);
    this.save();
  }

  setChangesAll(all: boolean): void {
    this.changesAll.set(all);
    this.save();
  }

  setImageDiffMode(mode: ImageDiffMode): void {
    this.imageDiffMode.set(mode);
    this.save();
  }

  private customEventColumns(): Partial<Record<EventColumn, number>> | undefined {
    const out: Partial<Record<EventColumn, number>> = {};
    for (const key of Object.keys(EVENT_COLUMN_DEFAULTS) as EventColumn[]) {
      if (this.eventColumns()[key] !== EVENT_COLUMN_DEFAULTS[key])
        out[key] = this.eventColumns()[key];
    }
    return Object.keys(out).length ? out : undefined;
  }

  /** Sets the width of an Events column, kept between {@link EVENT_COLUMN_MIN} and the maximum. */
  setEventColumn(column: EventColumn, width: number): void {
    const next = clampEventColumn(width, this.eventColumns()[column]);
    this.eventColumns.update((all) => ({ ...all, [column]: next }));
    this.save();
  }

  setFlowDirection(direction: "LR" | "TB"): void {
    this.flowDirection.set(direction);
    this.save();
  }

  /** Stores the comments of a worktree (an empty set removes the entry). */
  setLineComments(dir: string, set: CommentSet): void {
    const next = { ...this.lineComments() };
    if (set.pending.length || set.sent.length) next[dir] = set;
    else delete next[dir];
    this.lineComments.set(next);
    this.save();
  }

  setAgentBoardChips(chips: AgentBoardChips): void {
    this.agentBoardChips.set(chips);
    this.save();
  }

  selectGithubPage(page: GithubPage): void {
    this.githubPage.set(page);
    this.save();
  }

  setGithubShowEmpty(show: boolean): void {
    this.githubShowEmpty.set(show);
    this.save();
  }

  selectSettingsPage(id: string): void {
    this.settingsPage.set(id);
    this.save();
  }

  /** The collapsed groups of the settings tree, as `hx-settings-view` reports them. */
  setSettingsCollapsed(ids: readonly string[]): void {
    this.settingsCollapsed.set(new Set(ids));
    this.save();
  }

  /** Expands or collapses a subject group of the Runs view. */
  setRunGroupExpanded(key: string, expanded: boolean): void {
    this.expandedRunGroups.set(withKey(this.expandedRunGroups(), key, expanded));
    this.save();
  }

  /** Expands or collapses a milestone of the Runs overview. */
  setMilestoneExpanded(key: string, expanded: boolean): void {
    this.expandedMilestones.set(withKey(this.expandedMilestones(), key, expanded));
    this.save();
  }

  /** Expands or collapses a timeline line (a run) of the Runs view. */
  setRunExpanded(key: string, expanded: boolean): void {
    this.expandedRuns.set(withKey(this.expandedRuns(), key, expanded));
    this.save();
  }

  setRepoCollapsed(repo: string, collapsed: boolean): void {
    this.collapsedRepos.set(withKey(this.collapsedRepos(), repo, collapsed));
    this.save();
  }

  dismissHooksOffer(): void {
    this.hooksOfferDismissed.set(true);
    this.save();
  }

  setMachinesHidden(hidden: boolean): void {
    this.machinesHidden.set(hidden);
    this.save();
  }

  setOnboarding(state: OnboardingState): void {
    this.onboarding.set(state);
    this.save();
  }

  markDefaultsSeeded(): void {
    this.defaultsSeeded.set(true);
    this.save();
  }

  /** Records which agents have hooks installed (`installed`) and which do not (`gone`). */
  setHooksSeen(installed: readonly string[], gone: readonly string[]): void {
    const next = [...new Set([...this.hooksSeen().filter((a) => !gone.includes(a)), ...installed])];
    const cur = this.hooksSeen();
    if (next.length === cur.length && next.every((a) => cur.includes(a))) return;
    this.hooksSeen.set(next);
    this.save();
  }

  togglePanel(): void {
    this.panelOpen.update((open) => !open);
    this.save();
  }

  setPanelHeight(height: number): void {
    this.panelHeight.set(clampPanelHeight(height));
    this.save();
  }

  /** Selects a tab of the bottom panel and shows the panel; an unknown tab is ignored. */
  selectPanelTab(tab: string): void {
    if (!(PANEL_TABS as readonly string[]).includes(tab)) return;
    this.panelTab.set(tab);
    this.panelOpen.set(true);
    this.save();
  }

  /** Remembers whether the node `number` of the issue tree of `repo` is collapsed. */
  setIssueCollapsed(repo: string, number: number, collapsed: boolean): void {
    const rest = (this.collapsedIssues()[repo] ?? []).filter((n) => n !== number);
    const list = collapsed ? [...rest, number] : rest;
    const next = { ...this.collapsedIssues(), [repo]: list };
    if (!list.length) delete next[repo];
    this.collapsedIssues.set(next);
    this.save();
  }

  /** Stores the order of the spaces. */
  setSpaceOrder(ids: readonly string[]): void {
    this.spaceOrder.set([...new Set(ids)]);
    this.save();
  }

  /** Pins or unpins a space. */
  setSpacePinned(id: string, pinned: boolean): void {
    this.setMark(this.pinnedSpaces, id, pinned);
  }

  /** Notes that the user focused `id` at `at` (epoch ms); only the newest 200 spaces are kept. */
  touchSpace(id: string, at: number): void {
    if (!id || this.recentSpaces()[id] === at) return;
    const next = Object.entries({ ...this.recentSpaces(), [id]: at })
      .sort((a, b) => b[1] - a[1])
      .slice(0, RECENT_SPACES_LIMIT);
    this.recentSpaces.set(Object.fromEntries(next));
    this.save();
  }

  /** Drops the focus times of spaces that no longer exist; saves only when something went. */
  pruneRecentSpaces(existing: readonly string[]): void {
    const entries = Object.entries(this.recentSpaces());
    const keep = entries.filter(([id]) => existing.includes(id));
    if (keep.length === entries.length) return;
    this.recentSpaces.set(Object.fromEntries(keep));
    this.save();
  }

  /** Drops the pins of spaces that no longer exist; saves only when something went. */
  prunePinnedSpaces(existing: readonly string[]): void {
    this.pruneMarks(this.pinnedSpaces, existing);
  }

  setCardCollapsed(id: string, collapsed: boolean): void {
    this.setMark(this.collapsedCards, id, collapsed);
  }

  /** Drops the collapsed cards of spaces that no longer exist. */
  pruneCollapsedCards(existing: readonly string[]): void {
    this.pruneMarks(this.collapsedCards, existing);
  }

  setDetailsHidden(id: string, hidden: boolean): void {
    this.setMark(this.hiddenDetails, id, hidden);
  }

  private setMark(marks: WritableSignal<readonly string[]>, id: string, on: boolean): void {
    if (marks().includes(id) === on) return;
    marks.set(withMark(marks(), id, on));
    this.save();
  }

  pruneHiddenDetails(existing: readonly string[]): void {
    this.pruneMarks(this.hiddenDetails, existing);
  }

  private pruneMarks(marks: WritableSignal<readonly string[]>, existing: readonly string[]): void {
    const keep = marks().filter((id) => existing.includes(id));
    if (keep.length === marks().length) return;
    marks.set(keep);
    this.save();
  }

  /** Remembers the machine of a task for `dir`; `null` (this Mac) forgets it. */
  setTaskMachine(dir: string, machine: string | null): void {
    const next = { ...this.taskMachine() };
    if (machine) next[dir] = machine;
    else delete next[dir];
    this.taskMachine.set(next);
    this.save();
  }

  /** Shows all runs of the subject group `key` in `root`; `null` goes back to a single run. */
  setEventsAll(root: string, key: string | null): void {
    const next = { ...this.eventsAll() };
    if (key) next[root] = key;
    else delete next[root];
    this.eventsAll.set(next);
    this.save();
  }

  /** Stores the tab order of one space. */
  setTabOrder(spaceId: string, ids: readonly string[]): void {
    this.tabOrder.set({ ...this.tabOrder(), [spaceId]: [...new Set(ids)] });
    this.save();
  }

  /**
   * Drops closed tabs and closed spaces from the tab orders (`existing`: `tab_id`s per `space_id`);
   * saves only when something went.
   */
  pruneTabOrder(existing: ReadonlyMap<string, readonly string[]>): void {
    const next: Record<string, readonly string[]> = {};
    let changed = false;
    for (const [space, ids] of Object.entries(this.tabOrder())) {
      const alive = existing.get(space);
      const keep = alive ? ids.filter((id) => alive.includes(id)) : [];
      if (keep.length !== ids.length) changed = true;
      if (keep.length) next[space] = keep;
    }
    if (!changed) return;
    this.tabOrder.set(next);
    this.save();
  }

  /** Drops the ids of spaces that no longer exist; saves only when something went. */
  pruneSpaceOrder(existing: readonly string[]): void {
    const keep = this.spaceOrder().filter((id) => existing.includes(id));
    if (keep.length === this.spaceOrder().length) return;
    this.spaceOrder.set(keep);
    this.save();
  }

  /** Remembers a run command palette entry as the newest "Recent" one. */
  addRecentCommand(key: string): void {
    if (!key) return;
    this.recentCommands.update((keys) =>
      [key, ...keys.filter((k) => k !== key)].slice(0, RECENT_COMMANDS_LIMIT),
    );
    this.save();
  }

  /** Persists the editor area (open tabs, groups, split sizes, focus). */
  saveEditor(editor: unknown): void {
    this.editor = editor;
    this.save();
  }

  /** Zooms the terminals by `delta` points, or back to the configured size when `delta` is null. */
  zoomBy(delta: number | null): void {
    this.zoom.update((z) =>
      delta === null ? 0 : Math.max(-ZOOM_LIMIT, Math.min(ZOOM_LIMIT, z + delta)),
    );
  }

  toggleSidebar(): void {
    this.sidebarCollapsed.update((collapsed) => !collapsed);
    this.save();
  }

  /**
   * A click on a view of the activity bar: the active view collapses the sidebar, any other view
   * (also while collapsed) shows it; `keepOpen` (a tab view shows) never collapses. `known` are the valid view ids; an unknown id is ignored.
   */
  selectView(id: string, known: readonly string[], keepOpen = false): void {
    if (!known.includes(id)) return;
    if (id === this.activeView() && !this.sidebarCollapsed() && !keepOpen) {
      this.sidebarCollapsed.set(true);
    } else {
      this.activeView.set(id);
      this.sidebarCollapsed.set(false);
    }
    this.save();
  }

  /** Remembers whether the explorer folder at `path` is expanded. */
  setDirExpanded(path: string, expanded: boolean): void {
    const next = new Set(this.expandedDirs());
    if (expanded) next.add(path);
    else next.delete(path);
    this.expandedDirs.set(next);
    this.save();
  }

  private read(): string | null {
    try {
      return this.storage?.getItem(UI_STATE_KEY) ?? null;
    } catch {
      return null;
    }
  }

  private save(): void {
    const state: LayoutState = {
      sidebarWidth: this.sidebarWidth(),
      sidebarCollapsed: this.sidebarCollapsed(),
      editor: this.editor,
      activeView: this.activeView(),
      expandedDirs: [...this.expandedDirs()],
      panelOpen: this.panelOpen(),
      panelHeight: this.panelHeight(),
      panelTab: this.panelTab(),
      spacePanel: this.spacePanel.stored(),
      paneEditors: this.paneEditors.saved(),
      recentCommands: this.recentCommands().length ? [...this.recentCommands()] : undefined,
      spaceOrder: this.spaceOrder().length ? [...this.spaceOrder()] : undefined,
      pinnedSpaces: this.pinnedSpaces().length ? [...this.pinnedSpaces()] : undefined,
      collapsedCards: this.collapsedCards().length ? [...this.collapsedCards()] : undefined,
      hiddenDetails: this.hiddenDetails().length ? [...this.hiddenDetails()] : undefined,
      recentSpaces: Object.keys(this.recentSpaces()).length
        ? { ...this.recentSpaces() }
        : undefined,
      tabOrder: Object.keys(this.tabOrder()).length
        ? Object.fromEntries(Object.entries(this.tabOrder()).map(([s, t]) => [s, [...t]]))
        : undefined,
      taskMachine: Object.keys(this.taskMachine()).length ? { ...this.taskMachine() } : undefined,
      eventsAll: Object.keys(this.eventsAll()).length ? { ...this.eventsAll() } : undefined,
      collapsedIssues: Object.keys(this.collapsedIssues()).length
        ? Object.fromEntries(Object.entries(this.collapsedIssues()).map(([r, n]) => [r, [...n]]))
        : undefined,
      githubPage: this.githubPage() === "inbox" ? undefined : this.githubPage(),
      githubShowEmpty: this.githubShowEmpty() ? true : undefined,
      agentBoardChips: cleanChips(this.agentBoardChips()),
      changesLayout: this.changesLayout() === "inline" ? "inline" : undefined,
      changesAll: this.changesAll() ? true : undefined,
      imageDiffMode: this.imageDiffMode() === "split" ? undefined : this.imageDiffMode(),
      flowDirection: this.flowDirection() === "TB" ? "TB" : undefined,
      eventColumns: this.customEventColumns(),
      lineComments: Object.keys(this.lineComments()).length ? this.lineComments() : undefined,
      settingsPage: this.settingsPage() ?? undefined,
      settingsCollapsed: this.settingsCollapsed().size ? [...this.settingsCollapsed()] : undefined,
      expandedRunGroups: this.expandedRunGroups().size ? [...this.expandedRunGroups()] : undefined,
      expandedRuns: this.expandedRuns().size ? [...this.expandedRuns()] : undefined,
      collapsedRepos: this.collapsedRepos().size ? [...this.collapsedRepos()] : undefined,
      expandedMilestones: this.expandedMilestones().size
        ? [...this.expandedMilestones()]
        : undefined,
      hooksOfferDismissed: this.hooksOfferDismissed() ? true : undefined,
      hooksSeen: this.hooksSeen().length ? [...this.hooksSeen()] : undefined,
      defaultsSeeded: this.defaultsSeeded() ? true : undefined,
      machinesHidden: this.machinesHidden() ? true : undefined,
      onboarding: this.onboarding(),
    };
    try {
      this.storage?.setItem(UI_STATE_KEY, JSON.stringify(state));
    } catch {
      // storage full or blocked: the layout just does not persist
    }
  }
}
