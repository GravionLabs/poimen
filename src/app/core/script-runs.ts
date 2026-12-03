import { Injectable, computed, inject, signal } from "@angular/core";
import type { BackendEvent } from "./backend";
import { EditorTabs, SCRIPTS_TAB, previewPath } from "./editor-tabs";
import { NotificationCenter } from "./notification-center";
import { ScriptEntries, type ScriptEntry } from "./script-entries";
import { PreviewSelections } from "./preview-selection";
import {
  inputStart,
  missingInputs,
  runBlock,
  runEnd,
  type RunContext,
  type ScriptPlace,
  type ScriptRow,
  type ScriptRunOutcome,
} from "./scripts";
import { SpaceActions } from "./space-actions";
import { SpacesStore } from "./spaces-store";
import { TauriBridge } from "./tauri";

/** A run being prepared: which script, where, and what it was given so far. */
interface Pending {
  row: ScriptRow;
  place: ScriptPlace;
  spaceId: string;
  dir: string;
  inputs: Record<string, string>;
  context: RunContext;
}

/** The inputs dialog: one field per declared input. */
export interface InputsRequest extends Pending {
  /** The inputs that were required and empty at the last try of Run. */
  missing: readonly string[];
  busy: boolean;
}

/** The trust dialog of a script: what was read, whose hash a yes stores. */
export interface ScriptTrustRequest extends Pending {
  name: string;
  path: string;
  text: string;
  hash: string;
  changed: boolean;
}

/**
 * Runs agent scripts by hand (#1094, ADR 0019 "poimen as a host"): asks for the declared inputs,
 * asks for trust of a project script, starts the run in a new pane of the space and reports how it
 * ended in the notification center. Everything that decides (trust, the hash, the arguments) is
 * `scripts_run`'s; this only collects the answers and passes them on.
 */
@Injectable({ providedIn: "root" })
export class ScriptRuns {
  private readonly bridge = inject(TauriBridge);
  private readonly store = inject(SpacesStore);
  private readonly spaces = inject(SpaceActions);
  private readonly notifications = inject(NotificationCenter);
  private readonly selections = inject(PreviewSelections);
  private readonly tabs = inject(EditorTabs, { optional: true });
  private readonly entries = inject(ScriptEntries);

  private readonly _inputs = signal<InputsRequest | null>(null);
  /** The inputs dialog; `null` when closed. */
  readonly inputs = this._inputs.asReadonly();
  private readonly _trust = signal<ScriptTrustRequest | null>(null);
  /** The trust question; `null` when none. */
  readonly trust = this._trust.asReadonly();
  /** Panes of runs that are on, by terminal id, with the script's name. */
  private readonly running = new Map<string, string>();
  /** Exits seen for a terminal not yet known as a run: the end can come before the start resolves. */
  private readonly early = new Map<string, number | null | undefined>();

  /**
   * The file of the active file preview tab and the text selected in it. The Scripts tab is an
   * editor tab itself, so while it is the active tab the active preview of another group stands in.
   */
  readonly context = computed<RunContext>(() => {
    let id = this.tabs?.activeId() ?? null;
    if (id === SCRIPTS_TAB) {
      id =
        this.tabs
          ?.groups()
          .map((g) => g.activeId)
          .find((a) => a !== null && previewPath(a) !== null) ?? id;
    }
    const file = id === null ? null : previewPath(id);
    return { file, selection: this.selections.of(file) };
  });

  private starting = 0;
  private listening = false;

  /** Follows the ends of the runs; only once a run started, so the service costs nothing before. */
  private listen(): void {
    if (this.listening) return;
    this.listening = true;
    void this.bridge.listen<BackendEvent>("backend", (event) => this.onEvent(event));
  }

  /** Starts a script of the palette in the focused space; a remote space runs nothing (#1097). */
  startFocused(entry: ScriptEntry): void {
    const space = this.entries.space();
    if (space?.dir && !space.remote) {
      this.start(entry.row, entry.place, space.spaceId, space.dir);
    } else this.spaces.notify(`Script: ${entry.row.name}: there is no focused space`);
  }

  /**
   * Starts `row` in the space `spaceId` at `dir`. A script with inputs opens the dialog first;
   * nothing starts while the script cannot (`runBlock`).
   */
  start(row: ScriptRow, place: ScriptPlace, spaceId: string, dir: string): void {
    const context = this.context();
    const blocked = runBlock(row, context);
    if (blocked) {
      this.spaces.notify(`Script: ${row.name}: ${blocked}`);
      return;
    }
    const inputs = Object.fromEntries(row.inputs.map((i) => [i.name, inputStart(i)]));
    const pending: Pending = { row, place, spaceId, dir, inputs, context };
    if (row.inputs.length > 0) this._inputs.set({ ...pending, missing: [], busy: false });
    else void this.submit(pending, null);
  }

  /** Sets the value of the input `name` in the open dialog. */
  edit(name: string, value: string): void {
    this._inputs.update(
      (r) =>
        r && {
          ...r,
          inputs: { ...r.inputs, [name]: value },
          missing: r.missing.filter((m) => m !== name),
        },
    );
  }

  /** "Run" of the inputs dialog: the required inputs are checked before anything starts. */
  async submitInputs(): Promise<void> {
    const request = this._inputs();
    if (!request || request.busy) return;
    const missing = missingInputs(request.row.inputs, request.inputs);
    if (missing.length > 0) {
      this._inputs.set({ ...request, missing });
      return;
    }
    this._inputs.set(null);
    await this.submit(request, null);
  }

  /** Cancel of the inputs dialog: nothing starts. */
  cancelInputs(): void {
    this._inputs.set(null);
  }

  /** The answer to the trust dialog; a no starts nothing. */
  async answerTrust(trust: boolean): Promise<void> {
    const request = this._trust();
    this._trust.set(null);
    if (request && trust) await this.submit(request, request.hash);
  }

  private async submit(pending: Pending, trustedHash: string | null): Promise<void> {
    const { row, place, spaceId, dir, inputs, context } = pending;
    let outcome: ScriptRunOutcome;
    this.starting++;
    // Before the first start, so a run that ends at once is still reported.
    this.listen();
    try {
      outcome = await this.bridge.invoke<ScriptRunOutcome>("scripts_run", {
        spaceId,
        dir,
        place,
        file: row.fileName,
        inputs,
        activeFile: row.usesFile ? context.file : null,
        selection: row.usesSelection ? context.selection : null,
        trustedHash,
      });
    } catch (err) {
      this.starting--;
      if (this.starting === 0) this.early.clear();
      const reason = err && typeof err === "object" && "message" in err ? err.message : err;
      this.spaces.fail(`Script: ${row.name} did not start: ${String(reason)}`);
      return;
    }
    this.starting--;
    if (outcome.status === "ask") {
      if (this.starting === 0) this.early.clear();
      this._trust.set({ ...pending, ...outcome });
      return;
    }
    if (this.early.has(outcome.terminalId)) {
      const end = runEnd(this.early.get(outcome.terminalId));
      this.notifications.recordScriptRun(outcome.terminalId, outcome.name, end, Date.now());
    } else this.running.set(outcome.terminalId, outcome.name);
    if (this.starting === 0) this.early.clear();
    await this.store.refresh();
  }

  private onEvent(event: BackendEvent): void {
    if (event.kind !== "terminal.exited") return;
    const id = event.data?.terminal_id;
    const name = id === undefined ? undefined : this.running.get(id);
    if (id === undefined) return;
    if (name === undefined) {
      // Kept while a start is in flight; `submit` matches it when the start resolves.
      if (this.starting > 0) this.early.set(id, event.data?.exit_code);
      return;
    }
    this.running.delete(id);
    this.notifications.recordScriptRun(id, name, runEnd(event.data?.exit_code), Date.now());
  }
}
