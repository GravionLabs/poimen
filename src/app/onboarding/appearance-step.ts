import { ChangeDetectionStrategy, Component, computed, inject } from "@angular/core";
import { HxField, HxSelect, HxSelectButton } from "@gravionlabs/helix-ui";
import { appearance, type Appearance } from "../core/color-scheme";
import { SettingsStore, type ThemeSetting } from "../core/settings";
import { UserSchemes } from "../core/user-schemes";
import {
  APPEARANCE_FIXED_HINT,
  THEME_CHOICES,
  chosen,
  groupSchemes,
  selectedIn,
} from "../settings-view/appearance-settings";

interface SchemeList {
  side: Appearance;
  label: string;
  selected: string | null;
  options: { value: string; label: string }[];
}

/** Setup step `appearance`: the theme and the color scheme (`theme`, `colorSchema`). */
@Component({
  selector: "app-appearance-step",
  imports: [HxField, HxSelect, HxSelectButton],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./appearance-step.html",
  styleUrl: "./step.css",
})
export class AppearanceStep {
  private readonly store = inject(SettingsStore);
  private readonly schemes = inject(UserSchemes);

  protected readonly settings = this.store.settings;
  protected readonly themes = THEME_CHOICES;
  protected readonly fixedHint = APPEARANCE_FIXED_HINT;

  private readonly pair = computed(
    () => typeof this.settings().colorSchema === "object" && this.settings().colorSchema !== null,
  );
  /** A single scheme fixes light or dark, so the theme has no effect. */
  protected readonly fixed = computed(() => typeof this.settings().colorSchema === "string");

  /** One list for a single scheme; one per side while a light/dark pair is set. */
  protected readonly lists = computed<SchemeList[]>(() => {
    const registry = this.schemes.registry();
    const schema = this.settings().colorSchema;
    const groups = groupSchemes(registry);
    if (this.pair()) {
      return (["light", "dark"] as const).map((side) => ({
        side,
        label: side === "light" ? "Light color scheme" : "Dark color scheme",
        selected: selectedIn(schema, side, registry),
        options: groups[side].map((s) => ({ value: s.name, label: s.label })),
      }));
    }
    const selected = typeof schema === "string" ? schema : null;
    const scheme = selected === null ? undefined : registry.get(selected);
    return [
      {
        side: scheme ? appearance(scheme) : "dark",
        label: "Color scheme",
        selected,
        options: (["dark", "light"] as const).flatMap((side) =>
          groups[side].map((s) => ({ value: s.name, label: `${s.label} (${side})` })),
        ),
      },
    ];
  });

  protected setTheme(theme: unknown): void {
    if (theme === "light" || theme === "dark" || theme === "system") {
      void this.store.setTheme(theme satisfies ThemeSetting);
    }
  }

  protected setScheme(side: Appearance, name: unknown): void {
    if (typeof name !== "string") return;
    const schema = this.settings().colorSchema;
    void this.store.setColorSchema(chosen(schema, this.pair() ? "pair" : "single", side, name));
  }
}
