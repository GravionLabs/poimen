import { Injectable, inject, signal } from "@angular/core";
import { HxTheme } from "@gravionlabs/helix-ui";
import { appearance, deriveTokens, resolveScheme, type ColorScheme } from "./color-scheme";
import { UserSchemes } from "./user-schemes";

/**
 * Puts a scheme's derived tokens on `<html>`. A scheme that fixes light or dark (a single scheme) and a
 * preview set helix' light/dark through `HxTheme.setDark`, which does not change the stored `theme`.
 * Without a scheme (no `colorSchema`, `poimen`, or an unknown name) the tokens of `styles.css` are in
 * charge and `theme` picks light or dark.
 */
@Injectable({ providedIn: "root" })
export class ColorSchemeService {
  private readonly theme = inject(HxTheme);
  private readonly user = inject(UserSchemes);
  private applied: string[] = [];
  private lastName: string | null | undefined;
  private readonly _previewing = signal(false);
  /** A scheme is shown without being saved; the saved one is applied again when it ends. */
  readonly previewing = this._previewing.asReadonly();

  /**
   * Applies the scheme named by `colorSchema`. With `fixesDark` (a single scheme) it also sets light or
   * dark from the scheme's background; a side of a pair leaves that to `theme`. Returns whether a scheme
   * was applied. An unknown name warns once.
   */
  sync(name: string | null, fixesDark = true): boolean {
    const changed = name !== this.lastName;
    this.lastName = name;
    const scheme = resolveScheme(name, this.user.registry(), changed ? undefined : () => undefined);
    if (!scheme) {
      this.clear();
      return false;
    }
    this.apply(scheme, fixesDark);
    return true;
  }

  /** Shows a scheme without saving it; `revert` brings the saved one back. Unknown names are ignored. */
  preview(name: string): void {
    const scheme = resolveScheme(name, this.user.registry(), () => undefined);
    if (!scheme) return;
    this._previewing.set(true);
    this.apply(scheme, true);
  }

  /** Ends a preview: the saved scheme (and light or dark) is applied again. */
  revert(): void {
    this._previewing.set(false);
  }

  private apply(scheme: ColorScheme, fixesDark: boolean): void {
    const root = document.documentElement;
    const tokens = deriveTokens(scheme);
    for (const name of this.applied) if (!(name in tokens)) root.style.removeProperty(name);
    for (const [name, value] of Object.entries(tokens)) root.style.setProperty(name, value);
    this.applied = Object.keys(tokens);
    if (fixesDark) this.theme.setDark(appearance(scheme) === "dark");
  }

  private clear(): void {
    const root = document.documentElement;
    for (const name of this.applied) root.style.removeProperty(name);
    this.applied = [];
  }
}
