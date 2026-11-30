import { effect, inject, type EffectRef } from "@angular/core";
import { HxTheme } from "@gravionlabs/helix-ui";
import { fixedSchemeName, pickSchemeName } from "./color-scheme";
import { ColorSchemeService } from "./color-scheme-service";
import { SettingsStore } from "./settings";
import { UserSchemes } from "./user-schemes";

/**
 * Applies `theme` and `colorSchema` of config.json (call in an injection context). helix applies `theme`
 * to `HxTheme` through the `appearance.store` (`provideAppearanceSettings`) and follows the OS for
 * `system`; this sets it again here, so it is back after a fixed scheme or a preview. A single scheme
 * fixes light or dark (`HxTheme.setDark`, the stored `theme` stays) and wins: `dark` is read, so the
 * scheme is applied again whenever anything else changes it. A side of a pair follows `theme`. While a
 * scheme is previewed nothing is applied; its end applies the saved scheme again.
 */
export function followAppearance(): EffectRef {
  const prefs = inject(SettingsStore);
  const schemes = inject(ColorSchemeService);
  const theme = inject(HxTheme);
  const user = inject(UserSchemes);
  return effect(() => {
    const { theme: setting, colorSchema } = prefs.settings();
    if (schemes.previewing()) return;
    const fixed = fixedSchemeName(colorSchema, user.registry()) !== null;
    if (!fixed) theme.setMode(setting);
    schemes.sync(pickSchemeName(colorSchema, setting, theme.dark()), fixed);
  });
}
