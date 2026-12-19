import { Injectable, computed, inject } from "@angular/core";
import { SettingsStore } from "./settings";
import {
  ariaShortcut,
  formatShortcut,
  shortcutKeys,
  isMac,
  isViewChordKeptFromTerminal,
  matchShortcut,
  matchesAccelerator,
  type ShortcutAction,
} from "./shortcuts";
import { TauriBridge } from "./tauri";

/** The effective shortcuts (settings file over the defaults) and the event matcher. */
@Injectable({ providedIn: "root" })
export class Keymap {
  private readonly prefs = inject(SettingsStore);
  private readonly bridge = inject(TauriBridge);
  readonly shortcuts = computed(() => this.prefs.settings().shortcuts);
  readonly mac = isMac();

  match(event: KeyboardEvent, inTerminal: boolean): ShortcutAction | null {
    return matchShortcut(event, this.shortcuts(), {
      mac: this.mac,
      nativeMenu: this.bridge.nativeMenu,
      inTerminal,
    });
  }

  /** Whether a terminal keeps `event` from its program although no action runs for it. */
  keptFromTerminal(event: KeyboardEvent): boolean {
    return isViewChordKeptFromTerminal(event, this.shortcuts(), this.mac);
  }

  /** Whether `event` is the shortcut of `action`, for an action a view handles itself. */
  is(action: ShortcutAction, event: KeyboardEvent): boolean {
    return matchesAccelerator(event, this.shortcuts()[action], this.mac);
  }

  /** Display text of an action's shortcut for menus and tooltips; empty when unbound. */
  label(action: ShortcutAction): string {
    return formatShortcut(this.shortcuts()[action], this.mac);
  }

  /** The keys of an action's shortcut for `hxTooltipShortcut`; empty when unbound. */
  keys(action: ShortcutAction): string[] {
    return shortcutKeys(this.shortcuts()[action], this.mac);
  }

  /** The `aria-keyshortcuts` value of an action's shortcut; empty when unbound. */
  aria(action: ShortcutAction): string {
    return ariaShortcut(this.shortcuts()[action], this.mac);
  }
}
