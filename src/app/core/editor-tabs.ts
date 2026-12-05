import { BOARD_TAB } from "./board-tab";
import { Injectable, computed, effect, inject, signal, untracked } from "@angular/core";
import { AgentBoardFocus } from "./agent-board-focus";
import { joinPath } from "./path";
import { UiState } from "./ui-state";
import type { IconName } from "../ui/icon/icon";
import {
  fileName,
  previewKind,
  previewTitles,
  type PreviewKind,
} from "../file-preview/preview-model";
import type { Mode } from "./backend";
import {
  groupIds,
  removeGroup,
  rightGroup,
  setSplitSizes,
  splitGroup,
  type LayoutNode,
  type SplitDirection,
} from "./editor-layout";

/** The id of the settings tab; it is not a herdr pane, so it never reaches the terminal logic. */
export const SETTINGS_TAB = "poimen:settings";

/** The id of the removed deliver board tab (ADR 0005); a stored one opens the GitHub tab instead. */
const LEGACY_BOARD_TAB = "poimen:deliver-board";

/** The id of the GitHub pull request tab; like settings it is no herdr pane. */
export const GITHUB_TAB = "poimen:github";

/** The id of the Runs tab (agent runs grouped by subject, #584); no terminal either. */
export const DELIVER_TAB = "poimen:deliver";

/** The id of the Scripts tab (the agent scripts of the focused space, #1093); no terminal either. */
export const SCRIPTS_TAB = "poimen:scripts";

/** The id of the Agents tab (the board of every agent terminal, #1369); no terminal either. */
export const AGENTS_TAB = "poimen:agents";

/** Prefix of a flow tab id; the rest is the id of the pane whose agent run the tab shows. */
const FLOW_TAB_PREFIX = "poimen:flow:";

/** The id of the flow tab of `paneId` (at most one per pane). */
export function flowTab(paneId: string): string {
  return FLOW_TAB_PREFIX + paneId;
}

/** The pane a flow tab belongs to; `null` for any other tab. */
export function flowPane(id: string): string | null {
  return id.startsWith(FLOW_TAB_PREFIX) ? id.slice(FLOW_TAB_PREFIX.length) : null;
}

/** Prefix of a changes tab id; the rest is the directory (space or worktree) whose diff it shows. */
const CHANGES_TAB_PREFIX = "changes:";

/** The id of the changes tab of `dir` (at most one per directory). */
export function changesTab(dir: string): string {
  return CHANGES_TAB_PREFIX + dir;
}

/** The directory a changes tab belongs to; `null` for any other tab. */
export function changesDir(id: string): string | null {
  return id.startsWith(CHANGES_TAB_PREFIX) ? id.slice(CHANGES_TAB_PREFIX.length) : null;
}

/** Prefix of a file preview tab id; the rest is the absolute path of the file (#1004). */
const PREVIEW_TAB_PREFIX = "preview:";

/** What `of` reads from the id of a group's active tab; `null` without a tab. */
export function ofActiveTab(of: (id: string) => string | null) {
  return (group: EditorGroup): string | null =>
    group.activeId === null ? null : of(group.activeId);
}

/** The id of the preview tab of the file `path` (at most one per file). */
export function previewTab(path: string): string {
  return PREVIEW_TAB_PREFIX + path;
}

/** The file a preview tab shows; `null` for any other tab. */
export function previewPath(id: string): string | null {
  return id.startsWith(PREVIEW_TAB_PREFIX) ? id.slice(PREVIEW_TAB_PREFIX.length) : null;
}

/** Prefix of a pane editor tab id; the rest is the id of the pane whose files it shows (#1402). */
const PANE_EDITOR_TAB_PREFIX = "editor:";

/** The id of the editor tab of `paneId` (at most one per pane). */
export function paneEditorTab(paneId: string): string {
  return PANE_EDITOR_TAB_PREFIX + paneId;
}

/** The pane a pane editor tab belongs to; `null` for any other tab. */
export function paneEditorPane(id: string): string | null {
  return id.startsWith(PANE_EDITOR_TAB_PREFIX) ? id.slice(PANE_EDITOR_TAB_PREFIX.length) : null;
}

/** Prefix of a space overview tab id; the rest is the id of the space it shows. */
const SPACE_TAB_PREFIX = "poimen:space:";

/** The id of the overview tab of `spaceId` (at most one per space). */
export function spaceTab(spaceId: string): string {
  return SPACE_TAB_PREFIX + spaceId;
}

/** The space an overview tab belongs to; `null` for any other tab. */
export function spaceOfTab(id: string): string | null {
  return id.startsWith(SPACE_TAB_PREFIX) ? id.slice(SPACE_TAB_PREFIX.length) : null;
}

/**
 * What a tab shows: a herdr pane (live terminal), the settings view, GitHub, the flow of a
 * pane's agent run, the changes of a directory, a file preview, the files of a pane or the overview
 * of a space.
 */
export type TabKind =
  | "pane"
  | "settings"
  | "github"
  | "deliver"
  | "scripts"
  | "agents"
  | "board"
  | "flow"
  | "changes"
  | "preview"
  | "editor"
  | "space";

export function tabKind(id: string): TabKind {
  if (id === SETTINGS_TAB) return "settings";
  if (id === GITHUB_TAB) return "github";
  if (id === DELIVER_TAB) return "deliver";
  if (id === SCRIPTS_TAB) return "scripts";
  if (id === AGENTS_TAB) return "agents";
  if (id === BOARD_TAB) return "board";
  if (changesDir(id) !== null) return "changes";
  if (previewPath(id) !== null) return "preview";
  if (paneEditorPane(id) !== null) return "editor";
  if (spaceOfTab(id) !== null) return "space";
  return flowPane(id) !== null ? "flow" : "pane";
}

const KIND_ICONS: Partial<Record<TabKind, IconName>> = {
  settings: "settings",
  github: "github",
  deliver: "runs",
  scripts: "scripts",
  agents: "agents",
  board: "board",
  flow: "flow",
  changes: "changes",
  editor: "folderTree",
  space: "space",
};

/** The icon of a preview tab by the kind of its file (#1466). */
const PREVIEW_ICONS: Record<PreviewKind, IconName> = {
  markdown: "fileText",
  text: "fileCode",
  image: "fileImage",
  data: "table",
  other: "file",
};

/** The icon of a tab kind (#1033); a pane tab has none here: `withKindIcons` takes it from the pane's agent kind (#1215). */
export function tabKindIcon(id: string): IconName | undefined {
  const path = previewPath(id);
  if (path !== null) return PREVIEW_ICONS[previewKind(path)];
  return KIND_ICONS[tabKind(id)];
}

/**
 * The titles of the open preview tabs by tab id (#1466), so the tab bar, the "All tabs" menu and the
 * recent tabs show the same one. See `previewTitles`.
 */
export function previewTitlesOf(ids: readonly string[]): Map<string, string> {
  const paths = ids.map(previewPath).filter((path): path is string => path !== null);
  const titles = previewTitles(paths);
  return new Map(paths.map((path) => [previewTab(path), titles.get(path) ?? fileName(path)]));
}

/** `groups` (tabs by group id) with the icon of each tab's kind set. */
export function withKindIcons<T extends { id: string; icon?: IconName }>(
  groups: Map<number, T[]>,
  paneIcon?: (id: string) => IconName | undefined,
): Map<number, T[]> {
  return new Map(
    [...groups].map(([id, items]) => [
      id,
      items.map((item) => ({ ...item, icon: tabKindIcon(item.id) ?? paneIcon?.(item.id) })),
    ]),
  );
}

/** The pane a tab is about: the pane itself or that of a flow or editor tab; else `null`. */
export function tabPaneId(id: string): string | null {
  const kind = tabKind(id);
  if (kind === "pane") return id;
  return kind === "flow" ? flowPane(id) : paneEditorPane(id);
}

/** An open editor tab. A preview tab (not pinned) is replaced by the next preview, as in VS Code. */
export interface EditorTab {
  paneId: string;
  pinned: boolean;
}

/** One editor group: its own tabs and active tab. */
export interface EditorGroup {
  id: number;
  tabs: readonly EditorTab[];
  activeId: string | null;
}

/** Moves the item at `from` to index `to`; out-of-range or no-op moves return the same array. */
export function moveItem<T>(list: readonly T[], from: number, to: number): readonly T[] {
  if (from === to || from < 0 || from >= list.length || to < 0 || to >= list.length) return list;
  const next = [...list];
  const [item] = next.splice(from, 1);
  next.splice(to, 0, item);
  return next;
}

/** The persisted part of the editor area; modes are not kept (they follow the settings). */
export interface EditorSnapshot {
  groups: readonly EditorGroup[];
  layout: LayoutNode;
  focusedId: number;
}

function validLayout(node: unknown, seen: number[]): node is LayoutNode {
  if (typeof node !== "object" || node === null) return false;
  const n = node as Record<string, unknown>;
  if (!Number.isInteger(n["id"])) return false;
  if (n["kind"] === "group") {
    seen.push(n["id"] as number);
    return true;
  }
  const { children, sizes, dir } = n;
  return (
    n["kind"] === "split" &&
    (dir === "row" || dir === "column") &&
    Array.isArray(children) &&
    children.length >= 2 &&
    Array.isArray(sizes) &&
    sizes.length === children.length &&
    sizes.every((s) => typeof s === "number" && Number.isFinite(s) && s > 0) &&
    children.every((c) => validLayout(c, seen))
  );
}

/**
 * Checks stored editor state; anything inconsistent yields `null` (start with a blank editor).
 * Migration: a stored deliver board tab becomes the GitHub tab (merged when that is open too), and
 * the tabs in `dropIds` (panes of the removed plugin integration) are dropped.
 */
export function parseEditor(
  raw: unknown,
  dropIds: ReadonlySet<string> = new Set(),
): EditorSnapshot | null {
  if (typeof raw !== "object" || raw === null) return null;
  const { groups, layout, focusedId } = raw as Record<string, unknown>;
  if (!Array.isArray(groups) || groups.length === 0) return null;
  const panes = new Set<string>();
  const ids: number[] = [];
  const clean: EditorGroup[] = [];
  for (const g of groups as Record<string, unknown>[]) {
    if (typeof g !== "object" || g === null || !Number.isInteger(g["id"])) return null;
    if (!Array.isArray(g["tabs"])) return null;
    const tabs: EditorTab[] = [];
    const active = g["activeId"];
    let migratedActive: string | null = null;
    for (const t of g["tabs"] as Record<string, unknown>[]) {
      if (typeof t?.["paneId"] !== "string" || typeof t["pinned"] !== "boolean") return null;
      const stored = t["paneId"];
      if (panes.has(stored)) return null;
      panes.add(stored);
      if (dropIds.has(stored)) continue;
      const paneId = stored === LEGACY_BOARD_TAB ? GITHUB_TAB : stored;
      if (stored === active) migratedActive = paneId;
      if (!tabs.some((x) => x.paneId === paneId)) tabs.push({ paneId, pinned: t["pinned"] });
    }
    if (active !== null && (typeof active !== "string" || !panes.has(active))) return null;
    const shown = migratedActive ?? tabs[0]?.paneId ?? null;
    ids.push(g["id"] as number);
    clean.push({ id: g["id"] as number, tabs, activeId: active === null ? null : shown });
  }
  const leaves: number[] = [];
  if (!validLayout(layout, leaves)) return null;
  const sorted = (a: number[]) => [...a].sort((x, y) => x - y).join();
  if (new Set(ids).size !== ids.length || sorted(ids) !== sorted(leaves)) return null;
  if (typeof focusedId !== "number" || !ids.includes(focusedId)) return null;
  return { groups: clean, layout, focusedId };
}

function maxId(node: LayoutNode): number {
  return node.kind === "group" ? node.id : Math.max(node.id, ...node.children.map(maxId));
}

function without<V>(map: ReadonlyMap<string, V>, key: string): ReadonlyMap<string, V> {
  const next = new Map(map);
  next.delete(key);
  return next;
}

/**
 * The editor area: groups (each with its own tabs) laid out as a tree of splits, the focused group
 * and each tab's read-only/input mode. A pane is open in at most one group; `tabs` and `activeId`
 * are those of the focused group. UI state only: closing a tab never touches the herdr pane.
 */
/**
 * Where a pane of a layout tab opens (#657). `place`: in the group split off the group of `ofPaneId`
 * (tabs with the same `key` share it); `besidePaneId`: in the group that holds that pane (a child
 * tab opens with its parent); `main`: in the main (first) group.
 */
export interface OpenAt {
  place?: { ofPaneId: string; dir: SplitDirection; ratio: number; key: string };
  besidePaneId?: string;
  main?: boolean;
}

@Injectable({ providedIn: "root" })
export class EditorTabs {
  private readonly ui = inject(UiState);
  private readonly boardFocus = inject(AgentBoardFocus);
  private readonly restored = parseEditor(this.ui.storedEditor, this.ui.legacyPluginPaneIds);
  readonly groups = signal<readonly EditorGroup[]>(
    this.restored?.groups ?? [{ id: 1, tabs: [], activeId: null }],
  );
  readonly layout = signal<LayoutNode>(this.restored?.layout ?? { kind: "group", id: 1 });
  readonly focusedId = signal(this.restored?.focusedId ?? 1);
  /** The group each placement key (#657) opened, so tabs with the same `place` share it. */
  private readonly sharedGroups = new Map<string, number>();
  private nextId = this.restored
    ? Math.max(...this.groups().map((g) => g.id), maxId(this.layout())) + 1
    : 2;

  /**
   * The last active tab that belongs to a space (a pane, flow or space overview tab). A view about
   * "the focused space" reads it, so it keeps its space while it is the active tab itself (#1093).
   */
  readonly lastSpaceTab = signal<string | null>(null);

  private readonly focused = computed(
    () => this.groups().find((g) => g.id === this.focusedId()) ?? this.groups()[0],
  );
  readonly tabs = computed(() => this.focused().tabs);
  readonly activeId = computed(() => this.focused().activeId);
  /** The mode each stream really has, reported by its terminal view. */
  private readonly modes = signal<ReadonlyMap<string, Mode>>(new Map());
  /** Why a tab is read-only although input was wanted (another client holds the controller). */
  private readonly blockedBy = signal<ReadonlyMap<string, string>>(new Map());
  /** Modes the user chose per tab; a tab without an entry follows the `autoControl` setting. */
  private readonly choices = signal<ReadonlyMap<string, Mode>>(new Map());

  readonly openIds = computed(
    () => new Set(this.groups().flatMap((g) => g.tabs.map((t) => t.paneId))),
  );
  /** The titles of the open preview tabs by tab id: the tab bar, the "All tabs" menu and the recent tabs agree (#1466). */
  readonly previewTitles = computed(() => previewTitlesOf([...this.openIds()]));

  /** The ids of the tabs with unsaved changes; the tab bar marks them. */
  readonly unsaved = signal<ReadonlySet<string>>(new Set());
  /**
   * Asked before tabs close (#1337): `null` closes them at once, else the answer says whether they
   * close.
   */
  closeGuard: ((ids: readonly string[]) => Promise<boolean> | null) | null = null;

  constructor() {
    effect(() => {
      const id = this.activeId();
      if (id !== null && (tabPaneId(id) !== null || spaceOfTab(id) !== null))
        this.lastSpaceTab.set(id);
    });
    // An edit pins its preview tab (ADR 0023), so the next preview does not replace it.
    effect(() => {
      const ids = this.unsaved();
      untracked(() => ids.forEach((id) => this.pin(id)));
    });
    effect(() =>
      this.ui.saveEditor({
        groups: this.groups(),
        layout: this.layout(),
        focusedId: this.focusedId(),
      } satisfies EditorSnapshot),
    );
  }

  /**
   * Closes the tabs whose pane is not in `existing` (after a restart herdr may have lost them),
   * flow tabs included, and returns their ids.
   */
  prune(existing: ReadonlySet<string>): string[] {
    const gone = [...this.openIds()].filter((id) => {
      const paneId = tabPaneId(id);
      return paneId !== null && !existing.has(paneId);
    });
    gone.forEach((id) => this.close(id));
    return gone;
  }

  /** The group a pane is open in. */
  groupOf(paneId: string): EditorGroup | undefined {
    return this.groups().find((g) => g.tabs.some((t) => t.paneId === paneId));
  }

  /**
   * Opens a pane. An open pane is only activated (and pinned when `pin`). A new pane replaces the
   * focused group's preview tab in place, or is appended; `pin` makes it a pinned tab.
   */
  open(paneId: string, pin = false): void {
    if (this.groupOf(paneId)) {
      if (pin) this.pin(paneId);
      this.activate(paneId);
      return;
    }
    const group = this.focused();
    const tab: EditorTab = { paneId, pinned: pin };
    const previewAt = group.tabs.findIndex((t) => !t.pinned && !this.unsaved().has(t.paneId));
    let tabs: readonly EditorTab[];
    if (previewAt >= 0) {
      const replaced = group.tabs[previewAt].paneId;
      tabs = group.tabs.map((t, i) => (i === previewAt ? tab : t));
      // Replacing closes the tab: the guard drops what belongs to it (it has nothing unsaved).
      void this.closeGuard?.([replaced]);
      this.forget(replaced);
    } else {
      tabs = [...group.tabs, tab];
    }
    this.patch(group.id, { tabs, activeId: paneId });
  }

  /** Opens the settings tab (at most one) as a pinned tab, or activates it; on `page` when given. */
  openSettings(page?: string): void {
    if (page) this.ui.selectSettingsPage(page);
    this.openPinned(SETTINGS_TAB);
  }

  /** Opens the GitHub pull request tab (at most one) as a pinned tab, or activates it. */
  openGithub(): void {
    this.openPinned(GITHUB_TAB);
  }

  /** Opens the Runs tab (at most one) as a pinned tab, or activates it. */
  openDeliver(): void {
    this.openPinned(DELIVER_TAB);
  }

  /** Opens the Scripts tab (at most one) as a pinned tab, or activates it. */
  openScripts(): void {
    this.openPinned(SCRIPTS_TAB);
  }

  /** Opens the Agents tab (at most one) as a pinned tab, or activates it, and focuses its search (#1372). */
  openAgents(): void {
    this.openPinned(AGENTS_TAB);
    this.boardFocus.ask();
  }

  /** Opens the flow tab of `paneId` (at most one per pane) as a pinned tab, or activates it. */
  openFlow(paneId: string): void {
    this.openPinned(flowTab(paneId));
  }

  /** Opens the changes tab of `dir` (at most one per directory) as a pinned tab, or activates it. */
  openChanges(dir: string, file?: string): void {
    if (file) this.changesFocus.set({ dir, file });
    this.openPinned(changesTab(dir));
  }

  /** The file the next list of the changes tab of `dir` selects ("Show in Changes", #1003); read once. */
  readonly changesFocus = signal<{ dir: string; file: string } | null>(null);
  takeChangesFocus(dir: string): string | undefined {
    const wanted = this.changesFocus();
    if (wanted?.dir !== dir) return undefined;
    this.changesFocus.set(null);
    return wanted.file;
  }

  /** The file each open changes tab has selected, by directory (what the palette previews, #1004). */
  readonly changesSelection = signal<ReadonlyMap<string, string>>(new Map());
  setChangesSelection(dir: string, path: string | null): void {
    this.changesSelection.update((m) => {
      const next = new Map(m);
      if (path === null) next.delete(dir);
      else next.set(dir, path);
      return next;
    });
  }

  /** The palette entry "Preview File": the file selected in the active Changes tab; false without one. */
  previewSelectedFile(): boolean {
    const active = this.activeId();
    const dir = active === null ? null : changesDir(active);
    const file = dir === null ? undefined : this.changesSelection().get(dir);
    if (dir === null || !file) return false;
    this.openPreview(joinPath(dir, file));
    return true;
  }

  /**
   * Opens the preview tab of the file `path` (at most one per file), or activates it. `pin` makes it
   * a pinned tab; without it, it takes the place of the group's preview tab (see [`open`](#open)).
   */
  openPreview(path: string, pin = true): void {
    const id = previewTab(path);
    if (!pin) this.open(id);
    else {
      this.openPinned(id);
      this.pin(id);
    }
  }

  /** Opens the overview tab of `spaceId` (at most one per space) as a pinned tab, or activates it. */
  openSpace(spaceId: string): void {
    this.openPinned(spaceTab(spaceId));
  }

  /**
   * Opens the editor tab of `paneId` (at most one per pane), or activates it. It goes into the
   * group to the right of the one that shows the pane (the tab `shownAs`, opened first when no
   * group has it), splitting that group when it has none; with `sameGroup` into that group.
   */
  openPaneEditor(paneId: string, shownAs = paneId, sameGroup = false): void {
    const id = paneEditorTab(paneId);
    if (this.groupOf(id)) {
      this.activate(id);
      return;
    }
    this.open(shownAs, true);
    const base = this.groupOf(shownAs)!;
    const target = sameGroup ? base.id : rightGroup(this.layout(), base.id);
    const group = this.groups().find((g) => g.id === target);
    const tab = { paneId: id, pinned: true };
    if (!group) {
      this.splitOff(base.id, tab, "row");
      return;
    }
    this.patch(group.id, { tabs: [...group.tabs, tab], activeId: id });
    this.focusedId.set(group.id);
  }

  /** Puts `tab` into a new group split off `baseId`, focuses it and returns its id. */
  private splitOff(baseId: number, tab: EditorTab, dir: SplitDirection, ratio?: number): number {
    const id = this.nextId++;
    const splitId = this.nextId++;
    this.groups.update((gs) => [...gs, { id, tabs: [tab], activeId: tab.paneId }]);
    this.layout.update((l) => splitGroup(l, baseId, id, dir, splitId, ratio));
    this.focusedId.set(id);
    return id;
  }

  /** Appends a pinned tab to the focused group, or activates it when it is open anywhere. */
  openPinned(id: string): void {
    if (this.groupOf(id)) {
      this.activate(id);
      return;
    }
    const group = this.focused();
    this.patch(group.id, { tabs: [...group.tabs, { paneId: id, pinned: true }], activeId: id });
  }

  pin(paneId: string): void {
    const group = this.groupOf(paneId);
    if (!group || group.tabs.some((t) => t.paneId === paneId && t.pinned)) return;
    this.patch(group.id, {
      tabs: group.tabs.map((t) => (t.paneId === paneId ? { ...t, pinned: true } : t)),
    });
  }

  /** Activates a tab and focuses its group. */
  activate(paneId: string): void {
    const group = this.groupOf(paneId);
    if (!group) return;
    this.patch(group.id, { activeId: paneId });
    this.focusedId.set(group.id);
  }

  /** Activates the tab `delta` places after the active one in the focused group, wrapping around. */
  cycle(delta: number): void {
    const group = this.focused();
    if (group.tabs.length < 2) return;
    const at = group.tabs.findIndex((t) => t.paneId === group.activeId);
    const next = (at + delta + group.tabs.length) % group.tabs.length;
    this.patch(group.id, { activeId: group.tabs[next].paneId });
  }

  focusGroup(groupId: number): void {
    if (this.groups().some((g) => g.id === groupId)) this.focusedId.set(groupId);
  }

  /**
   * Closes a tab; the neighbor to its right (else left) becomes active when it was active. The last
   * tab of a group removes the group, unless it is the only one.
   */
  close(paneId: string): void {
    this.guarded([paneId], () => {
      if (this.detach(paneId)) this.forget(paneId);
    });
  }

  private guarded(ids: readonly string[], close: () => void): void {
    const answer = this.closeGuard?.(ids);
    if (!answer) close();
    else void answer.then((proceed) => proceed && close());
  }

  /**
   * Swaps the tab of `oldId` for one of `newId` at the same place, keeping its pinned state and
   * its active state. Only `oldId` is forgotten; without a tab of `oldId` it does nothing, and
   * when `newId` is open already `oldId` is just closed.
   */
  replace(oldId: string, newId: string): void {
    const group = this.groupOf(oldId);
    if (!group) return;
    if (this.groupOf(newId)) {
      this.close(oldId);
      return;
    }
    this.patch(group.id, {
      tabs: group.tabs.map((t) => (t.paneId === oldId ? { ...t, paneId: newId } : t)),
      activeId: group.activeId === oldId ? newId : group.activeId,
    });
    this.forget(oldId);
  }

  /**
   * A closed pane: its flow tab and its editor go, and its tab passes to `successor` (another leaf of its split
   * tab, see `paneSuccessor`) when there is one, else it closes too.
   */
  closePane(paneId: string, successor?: string): void {
    if (successor) this.replace(paneId, successor);
    else this.close(paneId);
    this.close(flowTab(paneId));
    this.close(paneEditorTab(paneId));
  }

  /**
   * Asked before panes end (#1406): unsaved files of their editor tabs need a choice first. A "yes"
   * closes those tabs; `false` keeps the panes.
   */
  async releasePaneEditors(paneIds: readonly string[]): Promise<boolean> {
    const ids = paneIds.map(paneEditorTab).filter((id) => this.unsaved().has(id));
    if (ids.length === 0) return true;
    const proceed = (await this.closeGuard?.(ids)) ?? true;
    if (proceed) ids.forEach((id) => this.detach(id) && this.forget(id));
    return proceed;
  }

  closeAll(): void {
    this.guarded([...this.openIds()], () => this.removeAll());
  }

  private removeAll(): void {
    this.groups.set([{ id: 1, tabs: [], activeId: null }]);
    this.layout.set({ kind: "group", id: 1 });
    this.focusedId.set(1);
    this.nextId = 2;
    this.modes.set(new Map());
    this.blockedBy.set(new Map());
    this.choices.set(new Map());
  }

  /** Reorders tabs inside a group (default: the focused one). */
  move(from: number, to: number, groupId = this.focusedId()): void {
    const group = this.groups().find((g) => g.id === groupId);
    if (group) this.patch(groupId, { tabs: moveItem(group.tabs, from, to) });
  }

  /**
   * Moves a tab into a new group beside its own (`row`: right, `column`: below) and focuses it.
   * A group with a single tab cannot split (it would leave an empty group).
   */
  split(paneId: string, dir: SplitDirection): void {
    const group = this.groupOf(paneId);
    if (!group || group.tabs.length < 2) return;
    const tab = { ...group.tabs.find((t) => t.paneId === paneId)!, pinned: true };
    this.detach(paneId);
    this.splitOff(group.id, tab, dir);
  }

  /**
   * Opens a pane of a layout tab in the group its placement names (#657); an open pane is only
   * activated. Without a usable target (the pane `of` is not open, the group is gone) it opens like
   * [`open`](#open). The tab is pinned so a later preview does not replace it; the user may move it
   * afterwards, which changes nothing on the server.
   */
  openAt(paneId: string, at: OpenAt, pin = false): void {
    if (this.groupOf(paneId)) {
      this.open(paneId, pin);
      return;
    }
    const tab = { paneId, pinned: true };
    let target: number | undefined;
    if (at.place) {
      const base = this.groupOf(at.place.ofPaneId);
      const shared = this.sharedGroups.get(at.place.key);
      if (shared !== undefined && this.groups().some((g) => g.id === shared)) target = shared;
      else if (base) {
        const id = this.splitOff(base.id, tab, at.place.dir, at.place.ratio);
        this.sharedGroups.set(at.place.key, id);
        return;
      }
    } else if (at.besidePaneId) target = this.groupOf(at.besidePaneId)?.id;
    else if (at.main) target = groupIds(this.layout())[0];
    const group = this.groups().find((g) => g.id === target);
    if (!group) {
      this.open(paneId, pin);
      return;
    }
    this.patch(group.id, { tabs: [...group.tabs, tab], activeId: paneId });
    this.focusedId.set(group.id);
  }

  /** Moves a tab into another group at `index` (default: the end); an emptied group is removed. */
  moveToGroup(paneId: string, targetId: number, index?: number): void {
    const source = this.groupOf(paneId);
    const target = this.groups().find((g) => g.id === targetId);
    if (!source || !target || source.id === targetId) return;
    const tab = { ...source.tabs.find((t) => t.paneId === paneId)!, pinned: true };
    this.detach(paneId);
    const at = Math.min(Math.max(index ?? Infinity, 0), target.tabs.length);
    const tabs = [...target.tabs];
    tabs.splice(at, 0, tab);
    this.patch(targetId, { tabs, activeId: paneId });
    this.focusedId.set(targetId);
  }

  setSizes(splitId: number, sizes: readonly number[]): void {
    this.layout.update((l) => setSplitSizes(l, splitId, sizes));
  }

  mode(paneId: string): Mode {
    return this.modes().get(paneId) ?? "observe";
  }

  /** The mode a tab asks for: the user's choice, else input when `autoControl` is on. */
  wanted(paneId: string, autoControl: boolean): Mode {
    return this.choices().get(paneId) ?? (autoControl ? "control" : "observe");
  }

  /** The user's choice for this tab; kept while the tab is open. */
  choose(paneId: string, mode: Mode): void {
    this.choices.update((m) => new Map(m).set(paneId, mode));
  }

  /** The reason the tab is read-only although input was wanted, else `null`. */
  blocked(paneId: string): string | null {
    return this.blockedBy().get(paneId) ?? null;
  }

  /** Records the real mode of a tab's stream. */
  report(paneId: string, mode: Mode, blocked: string | null): void {
    this.modes.update((m) => new Map(m).set(paneId, mode));
    this.blockedBy.update((m) => {
      const next = new Map(m);
      if (blocked) next.set(paneId, blocked);
      else next.delete(paneId);
      return next;
    });
  }

  private patch(groupId: number, change: Partial<Omit<EditorGroup, "id">>): void {
    this.groups.update((gs) => gs.map((g) => (g.id === groupId ? { ...g, ...change } : g)));
  }

  /** Takes a tab out of its group, fixing the active tab and removing a group left empty. */
  private detach(paneId: string): boolean {
    const group = this.groupOf(paneId);
    if (!group) return false;
    const index = group.tabs.findIndex((t) => t.paneId === paneId);
    const rest = group.tabs.filter((t) => t.paneId !== paneId);
    const activeId =
      group.activeId === paneId
        ? (rest[Math.min(index, rest.length - 1)]?.paneId ?? null)
        : group.activeId;
    if (rest.length === 0 && this.groups().length > 1) this.removeEmpty(group.id);
    else this.patch(group.id, { tabs: rest, activeId });
    return true;
  }

  private removeEmpty(groupId: number): void {
    const order = groupIds(this.layout());
    const at = order.indexOf(groupId);
    this.layout.update((l) => removeGroup(l, groupId) ?? l);
    this.groups.update((gs) => gs.filter((g) => g.id !== groupId));
    if (this.focusedId() === groupId) this.focusedId.set(order[at + 1] ?? order[at - 1]);
  }

  private forget(paneId: string): void {
    this.modes.update((m) => without(m, paneId));
    this.blockedBy.update((m) => without(m, paneId));
    this.choices.update((m) => without(m, paneId));
  }
}
