import { HxButton, HxMessage } from "@gravionlabs/helix-ui";
import { ChangeDetectionStrategy, Component, computed, inject } from "@angular/core";
import type { HiddenEntry } from "../core/palette-settings";
import { PaletteVisibility } from "../core/palette-visibility";
import { SettingsStore } from "../core/settings";

/**
 * Settings page "Palette" (#1218): the single detected entries the user hid per repository, with "Show"
 * to undo. The switches per source are toggle items of the page (workspace-settings.ts).
 */
@Component({
  selector: "app-palette-editor",
  imports: [HxButton, HxMessage],
  templateUrl: "./palette-editor.html",
  styleUrls: ["./editor-base.css"],
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class PaletteEditor {
  private readonly store = inject(SettingsStore);
  private readonly visibility = inject(PaletteVisibility);

  /** The repositories with hidden entries, by root. */
  protected readonly repositories = computed(() =>
    Object.entries(this.store.settings().palette.hidden).map(([root, entries]) => ({
      root,
      entries,
    })),
  );
  protected readonly writeError = this.store.writeError;

  protected show(root: string, entry: HiddenEntry): void {
    void this.visibility.setHidden(root, entry, false);
  }
}
