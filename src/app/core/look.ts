import { Injectable, effect, inject } from "@angular/core";
import { Title } from "@angular/platform-browser";
import { followAppearance } from "./appearance-sync";
import { windowTitle } from "./backend";
import { SettingsStore } from "./settings";
import { SpacesStore } from "./spaces-store";
import { TerminalColorSync } from "./terminal-colors";
import { applyUiFont } from "./ui-font";

/** The look of the window: theme and color scheme, terminal colors, font and window title. */
@Injectable({ providedIn: "root" })
export class Look {
  private readonly store = inject(SpacesStore);
  private readonly prefs = inject(SettingsStore);
  private readonly terminalColors = inject(TerminalColorSync);
  private readonly title = inject(Title);

  /** Starts following (call in an injection context); the returned function stops it. */
  start(): () => void {
    const title = effect(() =>
      this.title.setTitle(windowTitle(this.store.appChannel(), this.store.waiting())),
    );
    const appearance = followAppearance();
    const sendColors = () => this.terminalColors.update(this.prefs.settings().colors);
    // poimen-server answers color queries while no app is attached, with the colors shown here.
    // The tokens land on <html> after the effect above, so they are read when they change.
    const tokens = new MutationObserver(sendColors);
    tokens.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["class", "data-theme", "style"],
    });
    const colors = effect(sendColors);
    const font = effect(() => {
      const { uiFontFamily, uiFontSize } = this.prefs.settings();
      applyUiFont(document.documentElement, uiFontFamily, uiFontSize);
    });
    return () => {
      tokens.disconnect();
      for (const ref of [title, appearance, colors, font]) ref.destroy();
    };
  }
}
