import { Injectable, computed, inject, signal } from "@angular/core";
import type { BackendEvent } from "./backend";
import { EditorTabs, SCRIPTS_TAB, previewPath } from "./editor-tabs";
import { Machines } from "./machines";
import { NotificationCenter } from "./notification-center";
import { ScriptEntries, type ScriptEntry } from "./script-entries";
import { PreviewSelections } from "./preview-selection";
import { SafeOutputs } from "../safe-outputs-dialog/safe-outputs";
import type { MachineEvent } from "./remote-spaces";
import {
  inputStart,
  missingInputs,
  runBlock,
  runEnd,
  type RunContext,
  type ScriptAsk,
  type ScriptItem,
  type ScriptPlace,
  type ScriptRow,
  type ScriptRunOutcome,
  type ScriptTrustOutcome,
  type TrustAnswer,
} from "./scripts";
import { splitId } from "./snapshot";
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
  /** The issue or pull request the workflow runs on (ADR 0038). */
  event?: ScriptItem;
}

/** The inputs dialog: one field per declared input. */
export interface InputsRequest extends Pending {
  /** The inputs that were required and empty at the last try of Run. */
  missing: readonly string[];
  busy: boolean;
  /** Set when the values are for something else than a local run (`askInputs`). */
  then?: { heading: string; action: string; run: (inputs: Record<string, string>) => void };
}

/**
 * The trust dialog of a script: what was read, whose hash a yes stores. `run` is the run that
 * asked; `null` when the Scripts tab opened it for the schedule consent (#1357).
 */
export interface ScriptTrustRequest extends ScriptAsk {
  run: Pending | null;
  /** The space directory and the file name of the project script. */
  dir: string;
  file: string;
  /** A gh-aw workflow of `.github/workflows/`; else a script of `.agents/scripts/`. */
  place?: "workflows";
  /** The qualified space of a machine's script (#1599): the trust is stored for that machine. */
  remoteSpace?: string;
}

/**
 * Runs agent scripts by hand (#1094, ADR 0019 "poimen as a host"): asks for the declared inputs,
 * asks for trust of a project script, starts the run in a new pane of the space and reports how it
 * ended in the notification center. Everything that decides (trust, the hash, the arguments) is
 * `scripts_run`'s, for a space of a machine `scripts_remote_run`'s (#1097, the run is a terminal on
 * that machine); this only collects the answers and passes them on.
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
  private readonly machines = inject(Machines);
  private readonly safeOutputs = inject(SafeOutputs);

  private readonly _inputs = signal<InputsRequest | null>(null);
  /** The inputs dialog; `null` when closed. */
  readonly inputs = this._inputs.asReadonly();
  private readonly _trust = signal<ScriptTrustRequest | null>(null);
  /** The trust question; `null` when none. */
  readonly trust = this._trust.asReadonly();
  /** Panes of runs that are on, by terminal id (qualified for a machine), with the script's name. */
  private readonly running = new Map<string, string>();
  /** Exits seen for a terminal not yet known as a run: the end can come before the start resolves. */
  private readonly early = new Map<string, number | null | undefined>();
  /** The safe-output run id and directory of a local gh-aw run, by terminal id (#2111). */
  private readonly safeRuns = new Map<string, { run: string; dir: string }>();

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
    void this.bridge.listen<BackendEvent>("backend", (event) => this.onEvent(event, null));
    void this.bridge.listen<MachineEvent>("machine:event", (event) =>
      this.onEvent(event, event.machine),
    );
  }

  /** Why a run in `spaceId` cannot start: its machine is not connected (#693), or `runBlock`. */
  blockOf(row: ScriptRow, spaceId: string): string | null {
    const remote = splitId(spaceId).machine !== undefined;
    return this.machines.blockedReason(spaceId) ?? runBlock(row, this.context(), remote);
  }

  /** Starts a script of the palette in the focused space, also one of a machine (#1097). */
  startFocused(entry: ScriptEntry): void {
    const space = this.entries.space();
    if (space?.dir) {
      this.start(entry.row, entry.place, space.spaceId, space.dir);
    } else this.spaces.notify(`Script: ${entry.row.name}: there is no focused space`);
  }

  /**
   * Starts `row` in the space `spaceId` at `dir`. A script with inputs opens the dialog first;
   * nothing starts while the script cannot (`runBlock`). With `event` it is a workflow run on that
   * issue or pull request, which gives the `${{ github.* }}` expressions their values.
   */
  start(
    row: ScriptRow,
    listed: ScriptPlace,
    spaceId: string,
    dir: string,
    event?: ScriptItem,
  ): void {
    // A gh-aw workflow is listed with the project scripts but lives in `.github/workflows/`.
    const place: ScriptPlace = row.ghAw ? "workflows" : listed;
    const context = this.context();
    const blocked = this.blockOf(event ? { ...row, needsEvent: false } : row, spaceId);
    if (blocked) {
      this.spaces.notify(`Script: ${row.name}: ${blocked}`);
      return;
    }
    const inputs = Object.fromEntries(row.inputs.map((i) => [i.name, inputStart(i)]));
    const pending: Pending = {
      row,
      place,
      spaceId,
      dir,
      inputs,
      context,
      ...(event ? { event } : {}),
    };
    if (row.inputs.length > 0) this._inputs.set({ ...pending, missing: [], busy: false });
    else void this.submit(pending, null);
  }

  /**
   * Asks for the declared inputs of `row` in the same dialog and hands them to `then.run`
   * instead of starting a local run; a script without inputs is handed over at once.
   */
  askInputs(
    row: ScriptRow,
    spaceId: string,
    dir: string,
    then: NonNullable<InputsRequest["then"]>,
  ): void {
    if (row.inputs.length === 0) {
      then.run({});
      return;
    }
    const inputs = Object.fromEntries(row.inputs.map((i) => [i.name, inputStart(i)]));
    this._inputs.set({
      row,
      place: "workflows",
      spaceId,
      dir,
      inputs,
      context: this.context(),
      then,
      missing: [],
      busy: false,
    });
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
    if (request.then) request.then.run(request.inputs);
    else await this.submit(request, null);
  }

  /** Cancel of the inputs dialog: nothing starts. */
  cancelInputs(): void {
    this._inputs.set(null);
  }

  /**
   * The answer to the trust dialog. Cancel stores and starts nothing; "manual" trusts without the
   * schedule consent, "schedule" with it (#1357). A run that asked starts after the trust.
   */
  async answerTrust(answer: TrustAnswer): Promise<void> {
    const request = this._trust();
    this._trust.set(null);
    if (!request || answer === "cancel") return;
    const schedule = answer === "schedule" && request.schedule !== null;
    if (request.run) await this.submit(request.run, request.hash, schedule);
    else await this.storeTrust(request, schedule);
  }

  /**
   * The trust dialog for the schedule consent of a project script, opened from the Scripts tab
   * ("Schedule needs consent"): no run follows the answer.
   */
  async askSchedule(
    row: Pick<ScriptRow, "name" | "fileName" | "ghAw">,
    dir: string,
    spaceId?: string,
  ): Promise<void> {
    // A space of a machine reads the file there and keeps its trust for that machine (#1599).
    const remoteSpace =
      spaceId !== undefined && splitId(spaceId).machine !== undefined ? spaceId : undefined;
    const where = remoteSpace === undefined ? {} : { remoteSpace };
    const place: { place?: "workflows" } = row.ghAw ? { place: "workflows" } : {};
    try {
      const ask =
        remoteSpace === undefined
          ? await this.bridge.invoke<ScriptAsk>("scripts_trust_ask", {
              dir,
              file: row.fileName,
              ...place,
            })
          : await this.bridge.invoke<ScriptAsk>("scripts_remote_trust_ask", {
              spaceId: remoteSpace,
              dir,
              file: row.fileName,
            });
      this._trust.set({ ...ask, run: null, dir, file: row.fileName, ...where, ...place });
    } catch (err) {
      this.spaces.fail(`Script: ${row.name}: ${errorText(err)}`);
    }
  }

  private async storeTrust(request: ScriptTrustRequest, schedule: boolean): Promise<void> {
    const { dir, file, hash, name, remoteSpace } = request;
    const where = remoteSpace === undefined ? {} : { remoteSpace };
    const place: { place?: "workflows" } = request.place ? { place: request.place } : {};
    let outcome: ScriptTrustOutcome;
    try {
      outcome =
        remoteSpace === undefined
          ? await this.bridge.invoke<ScriptTrustOutcome>("scripts_trust", {
              dir,
              file,
              hash,
              schedule,
              ...place,
            })
          : await this.bridge.invoke<ScriptTrustOutcome>("scripts_remote_trust", {
              spaceId: remoteSpace,
              dir,
              file,
              hash,
              schedule,
            });
    } catch (err) {
      this.spaces.fail(`Script: ${name} was not trusted: ${errorText(err)}`);
      return;
    }
    if (outcome.status === "ask") {
      this._trust.set({ ...outcome, run: null, dir, file, ...where, ...place });
      return;
    }
    this.reportSchedule(name, outcome.scheduleError);
  }

  /** A trust was stored, but the local server did not take the schedule. */
  private reportSchedule(name: string, error: string | undefined): void {
    if (error) this.spaces.fail(`Script: ${name}: the schedule could not be registered: ${error}`);
  }

  private async submit(
    pending: Pending,
    trustedHash: string | null,
    schedule = false,
  ): Promise<void> {
    const { row, place, spaceId, dir, inputs, context, event } = pending;
    let outcome: ScriptRunOutcome;
    this.starting++;
    // Before the first start, so a run that ends at once is still reported.
    this.listen();
    const machine = splitId(spaceId).machine;
    const activeFile = row.usesFile ? context.file : null;
    try {
      outcome =
        machine === undefined
          ? await this.bridge.invoke<ScriptRunOutcome>("scripts_run", {
              spaceId,
              dir,
              place,
              file: row.fileName,
              inputs,
              activeFile,
              selection: row.usesSelection ? context.selection : null,
              trustedHash,
              schedule,
              ...(event ? { event } : {}),
            })
          : await this.bridge.invoke<ScriptRunOutcome>("scripts_remote_run", {
              spaceId,
              dir,
              file: row.fileName,
              place,
              inputs,
              activeFile,
              trustedHash,
              schedule,
            });
    } catch (err) {
      this.starting--;
      if (this.starting === 0) this.early.clear();
      this.spaces.fail(`Script: ${row.name} did not start: ${errorText(err)}`);
      return;
    }
    this.starting--;
    if (outcome.status === "ask") {
      if (this.starting === 0) this.early.clear();
      this._trust.set({ ...outcome, run: pending, dir, file: row.fileName });
      return;
    }
    this.reportSchedule(outcome.name, outcome.scheduleError);
    // The end notification names the machine of a remote run.
    const name = machine === undefined ? outcome.name : `${outcome.name} on ${machine}`;
    // Its preview opens when it ends; a run of a machine collects no safe outputs.
    if (machine === undefined && outcome.run) {
      this.safeRuns.set(outcome.terminalId, { run: outcome.run, dir });
    }
    if (this.early.has(outcome.terminalId)) {
      this.ended(outcome.terminalId, name, this.early.get(outcome.terminalId));
    } else this.running.set(outcome.terminalId, name);
    if (this.starting === 0) this.early.clear();
    await this.store.refresh();
  }

  /** An event of this machine's server (`machine` null) or of a machine's (#1097). */
  private onEvent(event: BackendEvent | MachineEvent, machine: string | null): void {
    if (event.kind !== "terminal.exited") return;
    const own = event.data?.terminal_id;
    if (own === undefined) return;
    const id = machine === null ? own : `${machine}::${own}`;
    const name = this.running.get(id);
    if (name === undefined) {
      // Kept while a start is in flight; `submit` matches it when the start resolves.
      if (this.starting > 0) this.early.set(id, exitCode(event));
      return;
    }
    this.running.delete(id);
    this.ended(id, name, exitCode(event));
  }

  /** A run ended: its notification, and the preview of its safe outputs when it has any. */
  private ended(id: string, name: string, code: number | null | undefined): void {
    this.notifications.recordScriptRun(id, name, runEnd(code), Date.now());
    const safe = this.safeRuns.get(id);
    if (safe === undefined) return;
    this.safeRuns.delete(id);
    void this.safeOutputs.show(safe.run, safe.dir);
  }
}

/** The text of an error of a command. */
function errorText(err: unknown): string {
  const reason = err && typeof err === "object" && "message" in err ? err.message : err;
  return String(reason);
}

/** The exit code of a `terminal.exited` event; `null`/`undefined`: ended by a signal. */
function exitCode(event: BackendEvent | MachineEvent): number | null | undefined {
  return (event.data as { exit_code?: number | null } | null)?.exit_code;
}
