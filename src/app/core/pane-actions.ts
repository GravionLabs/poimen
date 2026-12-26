import type { AccountChoice } from "./accounts";
import { Injectable, inject, signal } from "@angular/core";
import { PaneCloseGuard } from "./quit-guard";
import {
  agentKind,
  closeWarning,
  olderHost,
  paneDir,
  paneSuccessor,
  rowName,
  spaceContaining,
  spaceRoot,
  splitId,
  type Terminal,
  type SplitDirection,
} from "./snapshot";
import { SpacesStore } from "./spaces-store";
import { SettingsStore } from "./settings";
import { uniqueName } from "./named-layouts";
import { Machines } from "./machines";
import { SpaceActions } from "./space-actions";
import { TauriBridge } from "./tauri";
import { UiState } from "./ui-state";
import { StartGate } from "./start-gate";
import { ClosingPanes } from "./vanished-panes";

/** A dialog the user has to answer before a pane is created or closed. */
export type PaneDialogState =
  | { kind: "new"; workspaceId: string }
  | { kind: "close"; paneId: string; name: string; warning: string }
  | { kind: "restart"; paneId: string; name: string; have: string; bundled: string }
  | { kind: "agent"; paneId: string; name: string }
  | { kind: "save-layout"; tabId: string; current: string };

/**
 * A pane that was closed, and the leaf of its split tab that takes over its editor tab (resolved
 * before the close, since the snapshot read after it no longer has the pane); none for the last leaf.
 */
export interface PaneClosed {
  paneId: string;
  successor?: string;
}

/**
 * Creates, splits and closes herdr panes. herdr owns the result: each call only asks herdr, then
 * re-reads the snapshot (the events do the same, debounced). Closing always asks first.
 */
@Injectable({ providedIn: "root" })
export class PaneActions {
  private readonly bridge = inject(TauriBridge);
  private readonly closeGuard = inject(PaneCloseGuard, { optional: true });
  private readonly store = inject(SpacesStore);
  private readonly spaces = inject(SpaceActions);
  private readonly machines = inject(Machines, { optional: true });
  private readonly settings = inject(SettingsStore, { optional: true });
  private readonly ui = inject(UiState, { optional: true });
  private readonly gate = inject(StartGate);
  private readonly closingPanes = inject(ClosingPanes, { optional: true });

  /** Ratios waiting behind a request in flight, per `tab/split`; `null` = nothing waiting. */
  private readonly resizing = new Map<string, number | null>();
  private readonly _dialog = signal<PaneDialogState | null>(null);
  private readonly _error = signal<string | null>(null);
  /** The question waiting for an answer; `null` when none. */
  readonly dialog = this._dialog.asReadonly();
  /** Why the last action failed; cleared by the next one. */
  readonly error = this._error.asReadonly();

  /** Asks which type of pane to create in `workspaceId` (default: the first workspace) (#1049). */
  askNew(workspaceId?: string): void {
    const id = workspaceId ?? this.store.snapshot().spaces[0]?.space_id;
    if (!id) return;
    this._error.set(null);
    this._dialog.set({ kind: "new", workspaceId: id });
  }

  /** Asks for confirmation to close a pane. */
  askClose(paneId: string): void {
    const pane = this.store.pane(paneId);
    const tab = this.store.snapshot().tabs.find((t) => t.tab_id === pane?.tab_id);
    this._error.set(null);
    this._dialog.set({
      kind: "close",
      paneId,
      name: pane ? rowName(pane, tab?.label) : paneId,
      warning: closeWarning(pane),
    });
  }

  /** Asks for confirmation to restart a terminal on an older PTY host on the bundled one (#606). */
  askRestart(paneId: string): void {
    const pane = this.store.pane(paneId);
    const host = olderHost(pane);
    if (!pane || !host) return;
    const tab = this.store.snapshot().tabs.find((t) => t.tab_id === pane.tab_id);
    this._error.set(null);
    this._dialog.set({
      kind: "restart",
      paneId,
      name: rowName(pane, tab?.label),
      have: host.have,
      bundled: host.bundled,
    });
  }

  /** The pane actions that only ask: rename, save the layout, restart, close. */
  ask(paneId: string, action: string): void {
    if (action === "rename") this.askRename(paneId);
    else if (action === "save-layout") this.askSaveLayout(paneId);
    else if (action === "restart") this.askRestart(paneId);
    else if (action === "close") this.askClose(paneId);
  }

  /** Asks which agent to start (and what to call it) in the shell of `paneId`. */
  askStartAgent(paneId: string): void {
    const pane = this.store.pane(paneId);
    const tab = this.store.snapshot().tabs.find((t) => t.tab_id === pane?.tab_id);
    this._error.set(null);
    this._dialog.set({
      kind: "agent",
      paneId,
      name: pane ? rowName(pane, tab?.label) : paneId,
    });
  }

  /** The terminal whose name is edited in place (#1035); `null` when none. */
  readonly renaming = signal<string | null>(null);
  private readonly _renameBusy = signal(false);
  /** A rename is on its way: the field is disabled. */
  readonly renameBusy = this._renameBusy.asReadonly();

  /** Starts the inline rename of a terminal (double click, F2, "Rename" in the menu). */
  askRename(paneId: string): void {
    if (this.blocked(paneId)) return;
    this._error.set(null);
    // The field lives in the sidebar row: callers outside it (overview, tab menu) need it shown.
    this.ui?.sidebarCollapsed.set(false);
    this.renaming.set(paneId);
  }

  /** The user typed again: the last error is stale. */
  clearError(): void {
    this._error.set(null);
  }

  /** Ends the inline rename without saving. */
  cancelRename(): void {
    this.renaming.set(null);
    this._error.set(null);
  }

  /** Asks for the name of a layout made from the tab of `paneId` (with the tabs below it). */
  askSaveLayout(paneId: string): void {
    const pane = this.store.pane(paneId);
    const tab = this.store.snapshot().tabs.find((t) => t.tab_id === pane?.tab_id);
    if (!tab) {
      this._error.set("Only a tab of this Mac can be saved as a layout.");
      return;
    }
    const taken = (this.settings?.settings().layouts ?? []).map((l) => l.name);
    this._error.set(null);
    this._dialog.set({
      kind: "save-layout",
      tabId: tab.tab_id,
      current: uniqueName(tab.label.trim() || "layout", taken),
    });
  }

  /**
   * Saves the tab of the open dialog as a named layout of `layouts[]`: the server's tab and tree
   * with its child tabs. A name that exists or an invalid layout is an error, nothing is written.
   */
  async confirmSaveLayout(name: string): Promise<boolean> {
    const dialog = this._dialog();
    if (dialog?.kind !== "save-layout" || !this.settings) return false;
    const label = name.trim();
    const existing = this.settings.settings().layouts;
    if (!label) {
      this._error.set("A layout needs a name.");
      return false;
    }
    if (existing.some((l) => l.name === label)) {
      this._error.set(`A layout called "${label}" exists already.`);
      return false;
    }
    if (this.blocked(dialog.tabId)) return false;
    // The layout editor code is loaded only when a tab is saved.
    const { layoutFromTab } = await import("./named-layouts-edit");
    const layout = layoutFromTab(this.store.snapshot(), dialog.tabId, label);
    if (!layout) {
      this._error.set("The tab is gone.");
      return false;
    }
    this._dialog.set(null);
    this._error.set(null);
    if (!(await this.settings.setLayouts([...existing, layout]))) {
      this._error.set(this.settings.writeError() ?? "Cannot save the layout.");
      return false;
    }
    this.spaces.notify(`Saved layout "${label}"; edit it in Settings > Layouts.`);
    return true;
  }

  cancel(): void {
    this._dialog.set(null);
  }

  dismissError(): void {
    this._error.set(null);
  }

  /**
   * Creates a pane in the space of the open dialog, in the space's directory (the server's
   * default), and resolves to it. With `agent` the agent starts in the new pane; when that fails
   * the pane stays as a shell and `error` says why.
   */
  async confirmNew(
    agent?: { kind: string; args: string[] },
    account?: AccountChoice | null,
  ): Promise<Terminal | undefined> {
    const dialog = this._dialog();
    if (dialog?.kind !== "new") return undefined;
    this._dialog.set(null);
    if (this.blocked(dialog.workspaceId)) return undefined;
    if (agent && !(await this.mayStart(agent.kind, agent.args, account, dialog.workspaceId)))
      return undefined;
    const pane = await this.create(() =>
      this.bridge.invoke<string | null>("terminal_create", {
        spaceId: dialog.workspaceId,
        cwd: null,
      }),
    );
    if (pane && agent) {
      await this.run(() =>
        this.bridge.invoke("agent_start", {
          terminalId: pane.terminal_id,
          kind: agent.kind,
          name: null,
          args: agent.args,
          ...(account ? { account } : {}),
        }),
      );
    }
    return pane;
  }

  /**
   * Opens a terminal whose working directory is `dir`: a new tab in the space whose root contains
   * it, else in a new space for `dir` (its first terminal). Resolves to the terminal, if any.
   */
  async openTerminalIn(dir: string): Promise<Terminal | undefined> {
    const cwd = dir.trim();
    if (!cwd) return undefined;
    const spaceId = spaceContaining(this.store.snapshot(), cwd);
    if (spaceId) {
      if (this.blocked(spaceId)) return undefined;
      return this.create(() =>
        this.bridge.invoke<string | null>("terminal_create", { spaceId, cwd }),
      );
    }
    const outcome = await this.spaces.create(cwd, "");
    if (!outcome) return undefined;
    return spaceRoot(this.store.snapshot(), outcome.space_id);
  }

  /** Splits `paneId`; the new shell starts in the pane's directory. Resolves to the new pane. */
  async split(paneId: string, direction: SplitDirection): Promise<Terminal | undefined> {
    const pane = this.store.pane(paneId);
    if (this.blocked(paneId)) return undefined;
    return this.create(() =>
      this.bridge.invoke<string | null>("pane_split", {
        target: paneId,
        direction,
        cwd: (pane && paneDir(pane)) ?? null,
      }),
    );
  }

  /**
   * Sets the ratio of a split of a tab. A drag calls this on every move: while a request is in
   * flight only the latest ratio per split is kept and sent after it, so the server sees the last
   * position. Failures set `error`; the snapshot is re-read afterwards either way.
   */
  async resizeSplit(tabId: string, splitId: string, ratio: number): Promise<void> {
    if (this.blocked(tabId)) return;
    const key = `${tabId}/${splitId}`;
    if (this.resizing.has(key)) {
      this.resizing.set(key, ratio);
      return;
    }
    this.resizing.set(key, null);
    let next: number | null = ratio;
    while (next !== null) {
      try {
        await this.bridge.invoke("tab_resize_split", { tabId, splitId, ratio: next });
      } catch (err) {
        this._error.set(String(err));
      }
      next = this.resizing.get(key) ?? null;
      this.resizing.set(key, null);
    }
    this.resizing.delete(key);
    await this.store.refresh();
  }

  /** Focuses a pane of a tab on the server (shared by every client). Fire and forget. */
  async focusPane(tabId: string, terminalId: string): Promise<void> {
    if (this.blocked(tabId)) return;
    try {
      await this.bridge.invoke("tab_focus", { tabId, terminalId });
    } catch (err) {
      this._error.set(String(err));
    }
  }

  /** Closes the pane of the open dialog; resolves to it and its successor once herdr closed it. */
  async confirmClose(): Promise<PaneClosed | undefined> {
    const dialog = this._dialog();
    if (dialog?.kind !== "close") return undefined;
    this._dialog.set(null);
    this._error.set(null);
    if (this.blocked(dialog.paneId)) return undefined;
    if (this.closeGuard && !(await this.closeGuard.confirm([dialog.paneId]))) return undefined;
    const successor = paneSuccessor(this.store.snapshot(), dialog.paneId);
    const release = this.closingPanes?.hold([dialog.paneId]);
    try {
      await this.bridge.invoke("pane_close", { terminalId: dialog.paneId });
      await this.store.refresh();
    } catch (err) {
      release?.();
      this._error.set(String(err));
      return undefined;
    }
    return successor ? { paneId: dialog.paneId, successor } : { paneId: dialog.paneId };
  }

  /**
   * Restarts the pane of the open restart dialog: a new terminal with the same directory, program
   * and place replaces it. Resolves to the old pane and the new one as its successor, so the
   * host hands the editor tab over.
   */
  async confirmRestart(): Promise<PaneClosed | undefined> {
    const dialog = this._dialog();
    if (dialog?.kind !== "restart") return undefined;
    this._dialog.set(null);
    this._error.set(null);
    if (this.blocked(dialog.paneId)) return undefined;
    if (this.closeGuard && !(await this.closeGuard.confirm([dialog.paneId]))) return undefined;
    const release = this.closingPanes?.hold([dialog.paneId]);
    try {
      const created = await this.bridge.invoke<string | null>("pane_restart", {
        terminalId: dialog.paneId,
      });
      await this.store.refresh();
      return created ? { paneId: dialog.paneId, successor: created } : { paneId: dialog.paneId };
    } catch (err) {
      release?.();
      this._error.set(String(err));
      return undefined;
    }
  }

  /** Starts `kind` in the pane of the open agent dialog; the `args` field is split on whitespace into argv elements. */
  async confirmStartAgent(
    kind: string,
    name: string,
    args: string,
    account?: AccountChoice | null,
  ): Promise<boolean> {
    const dialog = this._dialog();
    if (dialog?.kind !== "agent" || !kind.trim()) return false;
    this._dialog.set(null);
    if (this.blocked(dialog.paneId)) return false;
    const argv = args.split(/\s+/).filter(Boolean);
    if (!(await this.mayStart(kind.trim(), argv, account, dialog.paneId))) return false;
    return this.run(() =>
      this.bridge.invoke("agent_start", {
        terminalId: dialog.paneId,
        kind: kind.trim(),
        name: name.trim() || null,
        args: argv,
        ...(account ? { account } : {}),
      }),
    );
  }

  /** Renames a pane (inline rename); an empty name clears it. */
  async rename(paneId: string, name: string, agent?: boolean): Promise<boolean> {
    if (this.blocked(paneId)) return false;
    const pane = this.store.pane(paneId);
    const isAgent = agent ?? (!!pane && !!agentKind(pane));
    this._renameBusy.set(true);
    const ok = await this.renameCall(paneId, name, isAgent);
    this._renameBusy.set(false);
    return ok;
  }

  private renameCall(paneId: string, name: string, isAgent: boolean): Promise<boolean> {
    return this.run(() =>
      isAgent
        ? this.bridge.invoke("agent_rename", { target: paneId, name: name.trim() || null })
        : this.bridge.invoke("pane_rename", { terminalId: paneId, label: name.trim() || null }),
    );
  }

  /** The start gate of the account, read from the server of the space or pane `id` (#1804). */
  private mayStart(
    program: string,
    args: readonly string[],
    account: AccountChoice | null | undefined,
    id: string,
  ): Promise<boolean> {
    return this.gate.confirm([
      { program, args, account: account?.name, machine: splitId(id).machine },
    ]);
  }

  /** Whether `id` is on a machine that is not connected; sets `error` to the reason (#693). */
  private blocked(id: string): boolean {
    const reason = this.machines?.blockedReason(id) ?? null;
    if (reason) this._error.set(reason);
    return reason !== null;
  }

  private async run(call: () => Promise<unknown>): Promise<boolean> {
    this._error.set(null);
    try {
      await call();
    } catch (err) {
      this._error.set(String(err));
      return false;
    }
    await this.store.refresh();
    return true;
  }

  private async create(call: () => Promise<string | null>): Promise<Terminal | undefined> {
    this._error.set(null);
    try {
      const id = await call();
      await this.store.refresh();
      return id ? this.store.pane(id) : undefined;
    } catch (err) {
      this._error.set(String(err));
      return undefined;
    }
  }
}
