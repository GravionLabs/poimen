import { NgTemplateOutlet } from "@angular/common";
import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  computed,
  effect,
  inject,
  signal,
  untracked,
} from "@angular/core";
import {
  HxButton,
  HxCheckbox,
  HxField,
  HxInput,
  HxMessage,
  HxSelect,
  HxTag,
  HxTooltip,
} from "@gravionlabs/helix-ui";
import { BotDialogState } from "../bot-dialog/bot-dialog-state";
import { EditorTabs } from "../core/editor-tabs";
import { GhAwCloud, runOnGitHubBlock, trialBlock } from "../core/gh-aw-cloud";
import { Machines, type MachineStatus } from "../core/machines";
import {
  missingPinned,
  pinKey,
  type PinnedScriptsMap,
  scriptRoot,
  withPinned,
  withoutPinned,
} from "../core/pinned-scripts-model";
import type { MachineEvent } from "../core/remote-spaces";
import { ScriptRuns } from "../core/script-runs";
import { Schedules } from "../core/schedules";
import { SpaceActions } from "../core/space-actions";
import {
  lastResultText,
  outcomeSeverity,
  scriptNextText,
  scheduleRootKey,
  scriptScheduleKey,
  scriptScheduleStates,
  type ScheduleOutcome,
  type ScriptScheduleState,
} from "../core/schedules-model";
import { ScriptSchedules } from "../core/script-schedules";
import { SettingsStore } from "../core/settings";
import {
  focusedScriptSpace,
  scriptsChangedRoot,
  scriptsListCall,
  type ScriptList,
  type ScriptPlace,
  type ScriptRow,
  type ScriptsChanged,
} from "../core/scripts";
import { ServerInstall } from "../core/server-install";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { LoadingRows } from "../ui/loading/loading-rows";
import { ScriptEditor } from "./script-editor";
import { ScriptEditorState } from "./script-editor-state";

/** Why a workflow that is switched off is not scheduled (#1890). */
function workflowOffReason(row: ScriptRow): string {
  return row.compiled
    ? "it also runs on GitHub (compiled lock file), so it is not triggered here unless you switch it on"
    : "off until you switch it on";
}

/** What the row of a script with `triggers` shows of its schedule (#1358). */
export interface ScriptScheduleView {
  next: string;
  last: {
    outcome: ScheduleOutcome;
    severity: ReturnType<typeof outcomeSeverity>;
    tip: string;
  } | null;
  /** The switch; `null` where nothing can be switched (a user script). */
  switch: { root: string; path: string; enabled: boolean } | null;
  /** Why the script is not scheduled. */
  reason: string | null;
  /** A scheduled gh-aw workflow: its recorded sandbox profile. */
  sandbox?: string | null;
  /** The GitHub triggers that do not run, beside a schedule that does (#1842). */
  github: readonly string[];
  /** The last event that fired a trigger of a gh-aw workflow (#2193). */
  triggeredBy?: string | null;
  /** The tools a triggered run drops, named. */
  dropped: string | null;
}

const PROJECT_SCRIPTS = /[\\/]\.agents[\\/]scripts$/;

/** The "New script" dialog while it is open. */
interface NewScript {
  /** The space directory of a project script, as it was when the dialog opened. */
  dir: string | null;
  place: ScriptPlace;
  /** Why the file name was refused. */
  error: string | null;
  busy: boolean;
}

/**
 * The Scripts tab (#1093): the agent scripts of the focused space and of the user (ADR 0019). It
 * follows the files through `scripts_watch` and its `scripts` event, and opens, creates and
 * deletes them in the editor (#1315). For a space of a machine it lists the project scripts that
 * machine's server reads (#1097): read-only, without user scripts, run on that machine.
 */
@Component({
  selector: "app-scripts-view",
  imports: [
    DialogShell,
    HxButton,
    HxCheckbox,
    HxField,
    HxInput,
    HxMessage,
    HxSelect,
    HxTag,
    HxTooltip,
    LoadingRows,
    NgTemplateOutlet,
    ScriptEditor,
  ],
  templateUrl: "./scripts-view.html",
  styleUrl: "./scripts-view.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ScriptsView {
  private readonly bridge = inject(TauriBridge);
  private readonly editor = inject(EditorTabs);
  private readonly store = inject(SpacesStore);
  private readonly runs = inject(ScriptRuns);
  private readonly cloud = inject(GhAwCloud);
  private readonly schedules = inject(ScriptSchedules);
  private readonly settings = inject(SettingsStore);
  private readonly machines = inject(Machines);
  private readonly scheduleList = inject(Schedules);
  private readonly actions = inject(SpaceActions);
  private readonly install = inject(ServerInstall);
  protected readonly state = inject(ScriptEditorState);
  protected readonly bots = inject(BotDialogState);

  protected readonly creating = signal<NewScript | null>(null);
  /** The places a new script can go: the project needs a space on this machine. */
  protected readonly places = computed(() => {
    const user = { label: "User directory", value: "user" };
    const project = { label: "Project (.agents/scripts/)", value: "project" };
    return this.creating()?.dir ? [project, user] : [user];
  });

  protected readonly space = computed(() =>
    focusedScriptSpace(
      [this.editor.lastSpaceTab(), ...this.editor.groups().map((g) => g.activeId)],
      this.store.all().spaces,
      this.store.panes(),
    ),
  );
  /** The space directory on this machine; `null` without one and for a remote space. */
  protected readonly dir = computed(() => {
    const space = this.space();
    return space && !space.remote ? (space.dir ?? null) : null;
  });
  /** The machine of the focused space (#1097); `null` for a space on this machine. */
  protected readonly machine = computed(() => this.space()?.machine ?? null);
  /** The focused space's machine with its state. */
  private readonly machineStatus = computed<MachineStatus | null>(() => {
    const name = this.machine();
    return name === null ? null : (this.machines.machines().find((m) => m.name === name) ?? null);
  });
  /** Why the scripts of the machine cannot be read: not connected (#693); `null` when they can. */
  protected readonly blocked = computed(() => {
    const space = this.space();
    return space && this.machine() !== null ? this.machines.blockedReason(space.spaceId) : null;
  });
  /** The machine's server is too old for `scripts.list`: the update offer of ADR 0013 (#865). */
  protected readonly outdated = computed(() => {
    const m = this.machineStatus();
    return m?.state === "incompatible" ? m : null;
  });
  /** What is read: the directory, and the machine it is on. */
  private readonly source = computed(
    () => ({ dir: this.space()?.dir ?? null, machine: this.machine(), blocked: this.blocked() }),
    { equal: (a, b) => a.dir === b.dir && a.machine === b.machine && a.blocked === b.blocked },
  );

  protected readonly list = signal<ScriptList | null>(null);

  /** The pin key of this list (`<machine>::<root>` on a machine); `null` without a project dir. */
  protected readonly root = computed(() => pinKey(this.machine(), this.list()?.projectDir));
  /** The scripts pinned for `root`, in order. */
  private readonly pinned = computed(() => {
    const root = this.root();
    return root ? (this.settings.settings().pinnedScripts[root] ?? []) : [];
  });
  /** Pinned names that are gone, invalid or hidden: shown once with Unpin (#1317). */
  protected readonly missing = computed(() => {
    const list = this.list();
    if (!list) return [];
    const counts = (row: ScriptRow) => row.errors.length === 0 && row.hidden === null;
    const available = [...list.project, ...list.user].filter(counts).map((row) => row.name);
    return missingPinned(this.pinned(), available);
  });
  protected readonly error = signal<string | null>(null);

  /**
   * The script schedules of the local server by machine and script; they follow its list (#1358).
   * The local server also holds the schedules of a machine's scripts (#1599).
   */
  private readonly scheduleStates = computed(() => {
    const states = new Map<string, ScriptScheduleState>();
    for (const state of scriptScheduleStates(this.scheduleList.list())) {
      states.set(scriptScheduleKey(state.machine, state.root, state.path), state);
    }
    return states;
  });

  private run = 0;

  constructor() {
    let unlisten: (() => void) | undefined;
    let destroyed = false;
    void this.bridge
      .listen<ScriptsChanged>("scripts", (event) => {
        if (this.machine() !== null || event.dir !== this.dir()) return;
        void this.read();
        // A changed or removed file loses its registration (#1357).
        const dir = this.dir();
        if (dir) void this.schedules.reconcile([dir]);
        void this.state.check();
      })
      .then((stop) => (destroyed ? stop() : (unlisten = stop)));
    let unlistenMachine: (() => void) | undefined;
    void this.bridge
      .listen<MachineEvent>("machine:event", (event) => {
        const root = scriptsChangedRoot(event);
        if (root === null || event.machine !== this.machine()) return;
        if (scriptRoot(this.list()?.projectDir) === root) void this.read();
      })
      .then((stop) => (destroyed ? stop() : (unlistenMachine = stop)));
    effect((onCleanup) => {
      const { machine, blocked } = this.source();
      // The machine's server watches its own files and sends `scripts.changed`.
      const dir = machine === null ? this.dir() : null;
      untracked(() => {
        this.list.set(null);
        this.error.set(null);
        if (machine === null) void this.bridge.invoke("scripts_watch", { dir });
        if (blocked === null) void this.read();
      });
      if (machine === null) onCleanup(() => void this.bridge.invoke("scripts_unwatch", { dir }));
    });
    let seen = this.state.written();
    effect(() => {
      const written = this.state.written();
      if (written === seen) return;
      seen = written;
      untracked(() => void this.read());
    });
    this.scheduleList.watch(inject(DestroyRef));
    // The file of a draft kept from an earlier visit may have changed since.
    void this.state.check();
    inject(DestroyRef).onDestroy(() => {
      destroyed = true;
      unlisten?.();
      unlistenMachine?.();
    });
  }

  private async read(): Promise<void> {
    const call = scriptsListCall(this.space());
    const run = ++this.run;
    try {
      const list = await this.bridge.invoke<ScriptList>(call.command, call.args);
      if (run !== this.run) return;
      this.list.set(list);
      this.error.set(null);
    } catch (e) {
      if (run !== this.run) return;
      this.list.set(null);
      this.error.set(e instanceof Error ? e.message : String(e));
    }
  }

  /** Why the title of `row` opens no editor: the scripts of a machine are read-only (#1315). */
  protected readonly readOnly = computed(() =>
    this.machine() === null ? null : "Scripts of a remote space are read-only",
  );

  /** Why the title of `row` opens no editor: read-only, or a gh-aw workflow (ADR 0038). */
  protected editBlock(row: ScriptRow): string | null {
    return this.readOnly() ?? (row.ghAw ? "gh-aw workflows are edited in the repository" : null);
  }

  protected open(place: ScriptPlace, row: ScriptRow): void {
    if (this.editBlock(row)) return;
    void this.state.open({ dir: this.dir(), place, file: row.fileName, path: row.path });
  }

  /** Why Run is disabled for `row`; `null` when it can run. */
  protected runReason(row: ScriptRow): string | null {
    const space = this.space();
    if (!space?.dir) return "no space is focused";
    return this.runs.blockOf(row, space.spaceId);
  }

  /** Why "Run on GitHub" is disabled for the workflow `row`; `null` when it is not. */
  protected cloudReason(row: ScriptRow): string | null {
    const space = this.space();
    return space?.dir ? runOnGitHubBlock(row, space.spaceId) : "no space is focused";
  }

  /** Why the workflow cannot be tried; `null` when it can. */
  protected trialReason(): string | null {
    const space = this.space();
    return space?.dir ? trialBlock(space.spaceId) : "no space is focused";
  }

  protected runOnGitHub(row: ScriptRow): void {
    const space = this.space();
    if (space?.dir && !this.cloudReason(row)) this.cloud.run(row, space.spaceId, space.dir);
  }

  protected tryWorkflow(row: ScriptRow): void {
    const space = this.space();
    if (space?.dir && !this.trialReason()) void this.cloud.trial(row, space.spaceId, space.dir);
  }

  /**
   * "Review schedule": the trust dialog for the schedule consent, without a run; for a space of a
   * machine the dialog reads the file there (#1599).
   */
  protected reviewSchedule(row: ScriptRow): void {
    const space = this.space();
    if (space?.dir) void this.runs.askSchedule(row, space.dir, space.spaceId);
  }

  /** Run of a row (#1094): in the focused space, in a new pane; on a machine there (#1097). */
  protected runScript(place: ScriptPlace, row: ScriptRow): void {
    const space = this.space();
    if (!space?.dir || this.runReason(row)) return;
    this.runs.start(row, place, space.spaceId, space.dir);
  }

  /** "Update server…": the install dialog of the Machines page (ADR 0013, #865). */
  protected updateServer(): void {
    const m = this.outdated();
    if (!m) return;
    this.editor.openSettings("machines");
    void this.install.open(m);
  }

  /** Writes `pinnedScripts` whole; the backend validates it again. */
  private save(pinned: PinnedScriptsMap): void {
    void this.settings.write(
      { pinnedScripts: pinned },
      "the pinned scripts",
      "set_pinned_scripts",
      {
        pinned,
      },
    );
  }

  private allPinned() {
    return this.settings.settings().pinnedScripts;
  }

  protected isPinned(row: ScriptRow): boolean {
    return this.pinned().includes(row.name);
  }

  protected pin(row: ScriptRow): void {
    const root = this.root();
    if (root) void this.save(withPinned(this.allPinned(), root, row.name));
  }

  protected unpin(name: string): void {
    const root = this.root();
    if (root) void this.save(withoutPinned(this.allPinned(), root, name));
  }

  protected askNew(): void {
    const dir = this.list()?.projectDir ? this.dir() : null;
    this.creating.set({ dir, place: dir ? "project" : "user", error: null, busy: false });
  }

  protected choosePlace(place: unknown): void {
    this.creating.update(
      (c) => c && { ...c, place: place === "project" ? "project" : "user", error: null },
    );
  }

  protected async create(name: string): Promise<void> {
    const asked = this.creating();
    if (!asked || asked.busy) return;
    this.creating.set({ ...asked, busy: true, error: null });
    let error: string;
    try {
      const result = await this.state.create(asked.dir, asked.place, name);
      if (result.status === "created") {
        this.creating.set(null);
        return;
      }
      error = result.reason;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
    this.creating.update((c) => c && { ...c, busy: false, error });
  }

  /**
   * The schedule of `row` for the row of the list; `null` without `triggers`. The schedule of a
   * machine's script is held by the local server too, and its runs start on the machine (#1599).
   */
  protected schedule(row: ScriptRow, place: ScriptPlace): ScriptScheduleView | null {
    if (row.errors.length > 0 || row.triggers.length === 0) return null;
    const dropped =
      row.droppedTools.length > 0 ? `A triggered run drops: ${row.droppedTools.join(", ")}` : null;
    if (place === "user") {
      const reason = "a user script has no schedule; only project scripts are scheduled";
      return { next: "Not scheduled", last: null, switch: null, reason, github: [], dropped };
    }
    if (row.githubReason && row.triggers.every((t) => t.startsWith("github "))) {
      const reason = row.githubReason;
      return { next: "Not scheduled", last: null, switch: null, reason, github: [], dropped };
    }
    const projectDir = this.list()?.projectDir;
    if (!projectDir) return null;
    const root = projectDir.replace(PROJECT_SCRIPTS, "");
    // A gh-aw workflow (#1890) is off until the user switches it on.
    const path = `${row.ghAw ? ".github/workflows" : ".agents/scripts"}/${row.fileName}`;
    const machine = this.machine();
    const state = this.scheduleStates().get(scriptScheduleKey(machine, root, path));
    const paused = this.scheduleList.list().paused;
    let reason: string | null = null;
    if (row.trust === "untrusted" || row.trust === "changed") reason = "waiting for trust";
    else if (row.needsScheduleConsent) reason = "needs consent";
    else if (row.ghAw && !state?.enabled) reason = workflowOffReason(row);
    else if (state?.reason) reason = state.reason;
    else if (!state) reason = "not registered with the server yet";
    else if (paused) reason = "paused: all schedules are paused";
    const view = state ?? { root, path, enabled: !row.ghAw, cron: [], github: [] };
    const last = state?.last;
    return {
      sandbox: row.sandbox
        ? `Sandbox profile: ${row.sandbox}. Not applied yet; a triggered run has limited tools.`
        : null,
      next:
        reason && !paused
          ? "Not scheduled"
          : scriptNextText({ ...view, reason: undefined }, paused),
      last: last
        ? {
            outcome: last.outcome,
            severity: outcomeSeverity(last.outcome),
            tip: lastResultText(last),
          }
        : null,
      // `triggers.disabledScripts` knows a machine's root as `<machine>::<root>`.
      switch: {
        root: scheduleRootKey(machine === null ? { root } : { root, machine }),
        path,
        enabled: view.enabled,
      },
      reason,
      github: row.githubReason ? [row.githubReason] : view.github,
      triggeredBy: state?.triggeredBy ? `Last trigger: ${state.triggeredBy}` : null,
      dropped,
    };
  }

  /** Writes `triggers.disabledScripts`; a switch that was not written goes back, with a toast. */
  protected async toggleSchedule(
    target: { root: string; path: string },
    event: Event,
  ): Promise<void> {
    const box = event.target as HTMLInputElement;
    const checked = box.checked;
    if (!(await this.scheduleList.setScriptEnabled(target.root, target.path, checked))) {
      box.checked = !checked;
      this.actions.fail(this.scheduleList.error() ?? "The schedule could not be changed.");
    }
  }

  protected title(row: ScriptRow): string {
    return row.errors.length > 0 ? row.fileName : row.name;
  }

  protected triggers(row: ScriptRow): string {
    return row.triggers.join(", ") || "none";
  }
}
