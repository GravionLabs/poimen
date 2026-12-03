import { Injectable, computed, effect, inject, untracked } from "@angular/core";
import { scriptRoot, type PinnedButton } from "./pinned-scripts-model";
import { ScriptEntries } from "./script-entries";
import { ScriptRuns } from "./script-runs";
import { runBlock } from "./scripts";
import { SettingsStore } from "./settings";

/**
 * The scripts pinned to the space toolbar (#1317): `pinnedScripts` of the user config per
 * repository root, the buttons of the focused space and their run, which is the palette's (#1094).
 */
@Injectable({ providedIn: "root" })
export class PinnedScripts {
  private readonly settings = inject(SettingsStore);
  private readonly entries = inject(ScriptEntries);
  private readonly runs = inject(ScriptRuns);

  /** The repository root of the focused space; `null` without a project directory. */
  readonly root = computed(() => scriptRoot(this.entries.listing()?.projectDir));

  /** The names pinned for the focused space's repository. */
  readonly names = computed(() => {
    const root = this.root();
    return root ? (this.settings.settings().pinnedScripts[root] ?? []) : [];
  });

  /** One button per pinned script that exists and counts, in the pinned order. */
  readonly buttons = computed<PinnedButton[]>(() => {
    const context = this.runs.context();
    const entries = this.entries.entries();
    const out: PinnedButton[] = [];
    for (const name of this.names()) {
      const entry = entries.find((e) => e.row.name === name);
      if (!entry) continue;
      out.push({
        name,
        description: entry.row.description,
        reason: runBlock(entry.row, context),
      });
    }
    return out;
  });

  constructor() {
    // The list follows the focused space; a changed file is the Scripts tab's watch.
    effect(() => {
      this.entries.space();
      untracked(() => void this.entries.reload());
    });
  }

  /** Starts the pinned script `name` in the focused space, like the palette does. */
  run(name: string): void {
    const entry = this.entries.entries().find((e) => e.row.name === name);
    if (entry) this.runs.startFocused(entry);
  }
}
