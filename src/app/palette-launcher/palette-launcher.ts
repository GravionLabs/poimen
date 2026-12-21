import { ChangeDetectionStrategy, Component, computed, inject } from "@angular/core";
import { HxPaletteButton } from "@gravionlabs/helix-app";
import { CommandPalette } from "../core/command-palette";
import { Keymap } from "../core/keymap";
import { APP_ICON } from "./app-icon";

/**
 * The button with the app icon at the bottom left of the shell: it opens poimen's own palette
 * (`CommandPalette`), not `HxPaletteRegistry`, the same as the `commandPalette` shortcut.
 */
@Component({
  selector: "app-palette-launcher",
  imports: [HxPaletteButton],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./palette-launcher.html",
})
export class PaletteLauncher {
  protected readonly palette = inject(CommandPalette);
  private readonly keymap = inject(Keymap);
  protected readonly icon = APP_ICON;
  protected readonly shortcut = computed(() => this.keymap.keys("commandPalette"));
  protected readonly ariaShortcuts = computed(() => this.keymap.aria("commandPalette"));
}
