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
  HxField,
  HxInput,
  HxMessage,
  HxSelect,
  HxTag,
  HxTooltip,
} from "@gravionlabs/helix-ui";
import { EditorTabs } from "../core/editor-tabs";
import {
  missingPinned,
  type PinnedScriptsMap,
  scriptRoot,
  withPinned,
  withoutPinned,
} from "../core/pinned-scripts-model";
import { ScriptRuns } from "../core/script-runs";
import { ScriptSchedules } from "../core/script-schedules";
import { SettingsStore } from "../core/settings";
import {
  focusedScriptSpace,
  runBlock,
  type ScriptList,
  type ScriptPlace,
  type ScriptRow,
  type ScriptsChanged,
} from "../core/scripts";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { LoadingRows } from "../ui/loading/loading-rows";
import { ScriptEditor } from "./script-editor";
import { ScriptEditorState } from "./script-editor-state";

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
 * deletes them in the editor (#1315). The project scripts of a remote space stay out of reach.
 */
@Component({
  selector: "app-scripts-view",
  imports: [
    DialogShell,
    HxButton,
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
  private readonly schedules = inject(ScriptSchedules);
  private readonly settings = inject(SettingsStore);
  protected readonly state = inject(ScriptEditorState);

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

  protected readonly list = signal<ScriptList | null>(null);

  /** The repository root the pins of this list belong to; `null` without a project directory. */
  protected readonly root = computed(() => scriptRoot(this.list()?.projectDir));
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

  private run = 0;

  constructor() {
    let unlisten: (() => void) | undefined;
    let destroyed = false;
    void this.bridge
      .listen<ScriptsChanged>("scripts", (event) => {
        if (event.dir !== this.dir()) return;
        void this.read();
        // A changed or removed file loses its registration (#1357).
        const dir = this.dir();
        if (dir) void this.schedules.reconcile([dir]);
        void this.state.check();
      })
      .then((stop) => (destroyed ? stop() : (unlisten = stop)));
    effect((onCleanup) => {
      const dir = this.dir();
      untracked(() => {
        this.list.set(null);
        this.error.set(null);
        void this.bridge.invoke("scripts_watch", { dir });
        void this.read();
      });
      onCleanup(() => void this.bridge.invoke("scripts_unwatch", { dir }));
    });
    let seen = this.state.written();
    effect(() => {
      const written = this.state.written();
      if (written === seen) return;
      seen = written;
      untracked(() => void this.read());
    });
    // The file of a draft kept from an earlier visit may have changed since.
    void this.state.check();
    inject(DestroyRef).onDestroy(() => {
      destroyed = true;
      unlisten?.();
    });
  }

  private async read(): Promise<void> {
    const dir = this.dir();
    const run = ++this.run;
    try {
      const list = await this.bridge.invoke<ScriptList>("scripts_list", { dir });
      if (run !== this.run) return;
      this.list.set(list);
      this.error.set(null);
    } catch (e) {
      if (run !== this.run) return;
      this.list.set(null);
      this.error.set(e instanceof Error ? e.message : String(e));
    }
  }

  protected open(place: ScriptPlace, row: ScriptRow): void {
    void this.state.open({ dir: this.dir(), place, file: row.fileName, path: row.path });
  }

  /** Why Run is disabled for `row`; `null` when it can run. */
  protected runReason(row: ScriptRow): string | null {
    const space = this.space();
    if (!space || space.remote || !space.dir) return "no space on this machine is focused";
    return runBlock(row, this.runs.context());
  }

  /** "Review schedule": the trust dialog for the schedule consent, without a run. */
  protected reviewSchedule(row: ScriptRow): void {
    const dir = this.dir();
    if (dir) void this.runs.askSchedule(row, dir);
  }

  /** Run of a row (#1094): in the focused space, in a new pane. */
  protected runScript(place: ScriptPlace, row: ScriptRow): void {
    const space = this.space();
    if (!space?.dir || space.remote || this.runReason(row)) return;
    this.runs.start(row, place, space.spaceId, space.dir);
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

  protected title(row: ScriptRow): string {
    return row.errors.length > 0 ? row.fileName : row.name;
  }

  protected triggers(row: ScriptRow): string {
    return row.triggers.join(", ") || "none";
  }
}
