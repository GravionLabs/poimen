import {
  ChangeDetectionStrategy,
  Component,
  computed,
  DestroyRef,
  type EnvironmentProviders,
  inject,
  Injectable,
  makeEnvironmentProviders,
  provideEnvironmentInitializer,
  signal,
  type TemplateRef,
  ViewChild,
} from "@angular/core";
import {
  HX_SETTINGS_PAGE_APPEARANCE,
  type HxAppearanceStore,
  type HxSettingsSection,
  HxSettingsRegistry,
  provideHxSettings,
} from "@gravionlabs/helix-desktop";
import {
  HxButton,
  HxField,
  HxInput,
  HxMessage,
  HxSelectButton,
  HxSwitch,
  HxTheme,
} from "@gravionlabs/helix-ui";
import {
  appearance,
  pickSchemeName,
  type Appearance,
  type ColorScheme,
} from "../core/color-scheme";
import { ColorSchemeService } from "../core/color-scheme-service";
import {
  defaultTerminalFontFamily,
  defaultTerminalFontSize,
  type ColorSchemeSetting,
  SettingsStore,
  type SoundKind,
  type ThemeSetting,
} from "../core/settings";
import { Sounds } from "../core/sounds";
import {
  COMMON_MONO_FONTS,
  COMMON_UI_FONTS,
  MAX_TERMINAL_FONT_SIZE,
  MAX_UI_FONT_SIZE,
  MIN_TERMINAL_FONT_SIZE,
  MIN_UI_FONT_SIZE,
} from "../core/ui-font";
import { UserSchemes } from "../core/user-schemes";

export type SchemeMode = "single" | "pair";

/** The scheme used for a side of a pair that has none yet. */
const DEFAULT_SIDE: Record<Appearance, string> = {
  light: "poimen-light",
  dark: "poimen-dark",
};

export const THEME_CHOICES: readonly { value: ThemeSetting; label: string }[] = [
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
  { value: "system", label: "System" },
];

/** The hint of the Color scheme section while a single scheme fixes light or dark. */
export const APPEARANCE_FIXED_HINT =
  "The color scheme fixes light or dark; use a light/dark pair to follow the appearance.";

/** The schemes by appearance, each group sorted by label. */
export function groupSchemes(
  registry: ReadonlyMap<string, ColorScheme>,
): Record<Appearance, ColorScheme[]> {
  const groups: Record<Appearance, ColorScheme[]> = { dark: [], light: [] };
  for (const scheme of registry.values()) groups[appearance(scheme)].push(scheme);
  for (const list of Object.values(groups)) list.sort((a, b) => a.label.localeCompare(b.label));
  return groups;
}

/** The scheme name that is selected in the list of `side`, or `null`. */
export function selectedIn(
  schema: ColorSchemeSetting | null,
  side: Appearance,
  registry: ReadonlyMap<string, ColorScheme>,
): string | null {
  if (schema === null) return null;
  if (typeof schema === "object") return schema[side];
  const scheme = registry.get(schema);
  return scheme && appearance(scheme) === side ? schema : null;
}

/** A pair that keeps a single scheme on its own side and the poimen colors on the other. */
export function pairOf(
  schema: ColorSchemeSetting | null,
  side: Appearance,
): { light: string; dark: string } {
  if (typeof schema === "object" && schema !== null) return schema;
  const pair = { ...DEFAULT_SIDE };
  if (typeof schema === "string") pair[side] = schema;
  return pair;
}

/** The `colorSchema` after choosing `name` in the list of `side`. */
export function chosen(
  schema: ColorSchemeSetting | null,
  mode: SchemeMode,
  side: Appearance,
  name: string,
): ColorSchemeSetting {
  return mode === "single" ? name : { ...pairOf(schema, side), [side]: name };
}

/**
 * The values of helix's Appearance page (theme, UI font) kept in config.json through `SettingsStore`, so
 * export/import and the settings watcher keep working and `HxTheme` stores nothing of its own. `store`
 * is read at each call: helix gets the object before the store can be injected.
 */
export function appearanceStore(store: () => SettingsStore): HxAppearanceStore {
  return {
    mode: () => store().settings().theme,
    setMode: async (mode) => void (await store().setTheme(mode)),
    uiFontFamily: () => store().settings().uiFontFamily ?? "",
    setUiFontFamily: async (family) => void (await store().setUiFontFamily(family)),
    uiFontSize: () => store().settings().uiFontSize,
    setUiFontSize: async (size) => void (await store().setUiFontSize(size)),
  };
}

/** What `AppearanceSettings` puts on helix's Appearance page while it has its templates. */
export interface AppearanceSource {
  /** poimen's sections after helix's Theme and Fonts. */
  extra(): readonly HxSettingsSection[];
  /** A section of helix as poimen shows it. */
  adapt(section: HxSettingsSection): HxSettingsSection;
}

/** poimen's part of the Appearance page, set by `AppearanceSettings` while it has its templates. */
@Injectable({ providedIn: "root" })
export class AppearanceSections {
  private readonly source = signal<AppearanceSource | null>(null);

  /** Read by helix whenever the page is shown or searched. */
  readonly sections = (): readonly HxSettingsSection[] => this.source()?.extra() ?? [];

  /** A section of helix as shown; unchanged while no source is set. */
  readonly adapt = (section: HxSettingsSection): HxSettingsSection =>
    this.source()?.adapt(section) ?? section;

  /** Shows `source` on the page; returns a function that removes it again. */
  provide(source: AppearanceSource): () => void {
    this.source.set(source);
    return () => {
      if (this.source() === source) this.source.set(null);
    };
  }
}

/**
 * helix's settings with its Appearance page (#1413): theme and UI font kept in config.json, no density
 * item (poimen has no compact layout), and poimen's sections Color scheme, Terminal font and Sounds.
 * helix's page is registered again with its sections passed through `AppearanceSections.adapt`: helix's
 * size control clamps and saves while typing, so the font rows keep poimen's fields (see the component).
 */
export function provideAppearanceSettings(): EnvironmentProviders {
  const ref: { store?: SettingsStore; sections?: AppearanceSections } = {};
  const store = (): SettingsStore => {
    if (!ref.store) throw new Error("provideAppearanceSettings: SettingsStore is not injected yet");
    return ref.store;
  };
  return makeEnvironmentProviders([
    // Runs before helix's initializer below, which reads the store.
    provideEnvironmentInitializer(() => {
      ref.store = inject(SettingsStore);
      ref.sections = inject(AppearanceSections);
    }),
    provideHxSettings({
      appearance: {
        store: appearanceStore(store),
        density: false,
        extraSections: () => ref.sections?.sections() ?? [],
      },
    }),
    // Runs after helix's initializer, which registered the page.
    provideEnvironmentInitializer(() => {
      const registry = inject(HxSettingsRegistry);
      const helix = registry.resolve(HX_SETTINGS_PAGE_APPEARANCE);
      if (helix?.id !== HX_SETTINGS_PAGE_APPEARANCE) return;
      const sections = inject(AppearanceSections);
      inject(DestroyRef).onDestroy(
        registry.registerPage({
          ...helix,
          sections: () => helix.sections().map((section) => sections.adapt(section)),
        }),
      );
    }),
  ]);
}

/**
 * poimen's sections of helix's Appearance page: renders nothing itself, it holds the templates of the
 * custom items (scheme lists, sounds, a write error) and registers the sections while it exists.
 */
@Component({
  selector: "app-appearance-settings",
  imports: [HxButton, HxField, HxInput, HxMessage, HxSelectButton, HxSwitch],
  templateUrl: "./appearance-settings.html",
  styleUrls: ["./editor-base.css", "./appearance-settings.css"],
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class AppearanceSettings {
  private readonly store = inject(SettingsStore);
  private readonly schemes = inject(ColorSchemeService);
  private readonly user = inject(UserSchemes);
  private readonly sounds = inject(Sounds);
  private readonly theme = inject(HxTheme);

  /** Static queries: helix reads the templates in the first change detection. */
  @ViewChild("schemeList", { static: true })
  private schemeList!: TemplateRef<unknown>;
  @ViewChild("soundRows", { static: true })
  private soundRows!: TemplateRef<unknown>;
  @ViewChild("themeChoice", { static: true })
  private themeChoice!: TemplateRef<unknown>;
  @ViewChild("uiFontRow", { static: true })
  private uiFontRow!: TemplateRef<unknown>;
  @ViewChild("terminalFontRow", { static: true })
  private terminalFontRow!: TemplateRef<unknown>;
  @ViewChild("writeErrorMessage", { static: true })
  private writeErrorMessage!: TemplateRef<unknown>;

  protected readonly settings = this.store.settings;
  protected readonly writeError = this.store.writeError;
  protected readonly groups = computed(() => groupSchemes(this.user.registry()));
  protected readonly sides: readonly Appearance[] = ["dark", "light"];
  protected readonly mode = computed<SchemeMode>(() =>
    typeof this.settings().colorSchema === "object" ? "pair" : "single",
  );
  /** A saved single scheme fixes light or dark, so the theme has no effect. */
  protected readonly appearanceFixed = computed(
    () => this.mode() === "single" && this.settings().colorSchema !== null,
  );

  protected readonly themeChoices = THEME_CHOICES;
  protected readonly monoFonts = COMMON_MONO_FONTS;
  protected readonly uiFonts = COMMON_UI_FONTS;
  protected readonly uiSizeRange = [MIN_UI_FONT_SIZE, MAX_UI_FONT_SIZE] as const;
  protected readonly terminalSizeRange = [MIN_TERMINAL_FONT_SIZE, MAX_TERMINAL_FONT_SIZE] as const;
  /** The effective default terminal font and size, shown as placeholders. */
  protected readonly defaultTerminalFont = defaultTerminalFontFamily(
    getComputedStyle(document.documentElement).getPropertyValue("--font-mono").trim(),
  );
  protected readonly defaultTerminalSize = defaultTerminalFontSize();

  constructor() {
    const destroy = inject(DestroyRef);
    // The color scheme had a page of its own.
    inject(HxSettingsRegistry).retire("color-scheme", "appearance");
    destroy.onDestroy(
      inject(AppearanceSections).provide({
        extra: () => this.sections(),
        adapt: (section) => this.adapt(section),
      }),
    );
    // A preview whose list goes away without a blur would otherwise stay.
    destroy.onDestroy(() => {
      if (this.schemes.previewing()) this.schemes.revert();
    });
  }

  /**
   * helix's Theme and Fonts as the former page showed them: the theme control without a heading or label,
   * and the UI font family and size side by side. The size is a plain number field that saves on change, so
   * a size out of range shows the message and writes nothing (helix's control clamps and saves per key).
   */
  private adapt(section: HxSettingsSection): HxSettingsSection {
    const keywords = section.items.flatMap((item) => [item.label, ...(item.keywords ?? [])]);
    if (section.id === "theme") {
      const theme = section.items.find((item) => item.id === "theme");
      if (!theme) return section;
      const rest = section.items.filter((item) => item !== theme);
      return {
        id: section.id,
        items: [
          {
            id: "theme",
            kind: "custom",
            label: "",
            keywords: [section.title ?? "", ...keywords, "Light", "Dark", "System"],
            template: this.themeChoice,
          },
          ...rest,
        ],
      };
    }
    if (section.id === "fonts") {
      return {
        ...section,
        items: [
          {
            id: "ui-font",
            kind: "custom",
            label: "",
            keywords: ["UI font family", "UI font size", ...keywords],
            template: this.uiFontRow,
          },
        ],
      };
    }
    return section;
  }

  /** The sections after helix's Theme and Fonts; read whenever helix shows or searches the page. */
  private sections(): HxSettingsSection[] {
    const sections: HxSettingsSection[] = [];
    if (this.writeError() !== null) {
      sections.push({
        id: "write-error",
        items: [
          {
            id: "write-error",
            kind: "custom",
            label: "",
            keywords: [],
            template: this.writeErrorMessage,
          },
        ],
      });
    }
    sections.push(
      {
        id: "color-scheme",
        title: "Color scheme",
        description: this.appearanceFixed() ? APPEARANCE_FIXED_HINT : undefined,
        items: [
          {
            id: "schemes",
            kind: "custom",
            // No label: the lists have their own headings.
            label: "",
            keywords: [
              "Color scheme",
              "Single scheme",
              "Light/dark pair",
              "Dark schemes",
              "Light schemes",
            ],
            template: this.schemeList,
          },
        ],
      },
      {
        id: "terminal-font",
        title: "Terminal font",
        items: [
          {
            id: "terminal-font",
            kind: "custom",
            label: "",
            keywords: ["Terminal font family", "Terminal font size", "monospace"],
            template: this.terminalFontRow,
          },
        ],
      },
      {
        id: "sounds",
        title: "Sounds",
        description:
          "Play a sound when an agent you are not looking at is blocked or done. The file is optional (up to 1 MiB); without one, a built-in tone plays.",
        items: [
          {
            id: "sounds",
            kind: "custom",
            label: "",
            keywords: ["Sound when blocked", "Sound when done", "Test"],
            template: this.soundRows,
          },
        ],
      },
    );
    return sections;
  }

  protected setTheme(theme: ThemeSetting): void {
    void this.store.setTheme(theme);
  }

  protected setFont(which: "terminal" | "ui", event: Event): void {
    const value = (event.target as HTMLInputElement).value;
    void (which === "terminal"
      ? this.store.setTerminalFontFamily(value)
      : this.store.setUiFontFamily(value));
  }

  /** Saves on change; a size out of range is not written, shows the message and the field gets the saved size back. */
  protected setFontSize(which: "terminal" | "ui", event: Event): void {
    const input = event.target as HTMLInputElement;
    const empty = input.value.trim() === "";
    const size = empty ? Number.NaN : Number(input.value);
    // An empty terminal size removes the key: the platform default applies again.
    const write =
      which === "terminal"
        ? empty
          ? this.store.clearTerminalFontSize()
          : this.store.setTerminalFontSize(size)
        : this.store.setUiFontSize(size);
    void write.then((ok) => {
      if (!ok)
        input.value = String(this.settings()[which === "terminal" ? "fontSize" : "uiFontSize"]);
    });
  }

  protected selected(side: Appearance): string | null {
    return selectedIn(this.settings().colorSchema, side, this.user.registry());
  }

  /** The option that takes the tab stop of a list: the selected one, else the first. */
  protected tabStop(side: Appearance, name: string, index: number): boolean {
    const selected = this.selected(side);
    return selected !== null && this.groups()[side].some((s) => s.name === selected)
      ? selected === name
      : index === 0;
  }

  protected readonly modeChoices: readonly {
    value: SchemeMode;
    label: string;
  }[] = [
    { value: "single", label: "Single scheme" },
    { value: "pair", label: "Light/dark pair" },
  ];

  protected setMode(mode: SchemeMode): void {
    const schema = this.settings().colorSchema;
    if (mode === "pair" && typeof schema !== "object") {
      const scheme = typeof schema === "string" ? this.user.registry().get(schema) : undefined;
      void this.store.setColorSchema(pairOf(schema, scheme ? appearance(scheme) : "dark"));
    } else if (mode === "single" && typeof schema === "object" && schema !== null) {
      // A pair leaves light or dark to the theme, so HxTheme says which side is shown.
      const picked = pickSchemeName(schema, this.settings().theme, this.theme.dark());
      void this.store.setColorSchema(picked ?? schema.dark);
    }
  }

  protected preview(name: string): void {
    this.schemes.preview(name);
  }

  protected save(side: Appearance, name: string): void {
    void this.store.setColorSchema(chosen(this.settings().colorSchema, this.mode(), side, name));
  }

  /** The mouse leaves the list: keep previewing the focused option, else restore the saved scheme. */
  protected leave(event: MouseEvent): void {
    const list = event.currentTarget as HTMLElement;
    const focused = list.querySelector<HTMLElement>('[role="option"]:focus');
    if (focused?.dataset["name"]) this.schemes.preview(focused.dataset["name"]);
    else this.schemes.revert();
  }

  /** Focus leaves the list: restore the saved scheme. */
  protected blur(event: FocusEvent): void {
    const list = event.currentTarget as HTMLElement;
    if (!(event.relatedTarget instanceof Node && list.contains(event.relatedTarget))) {
      this.schemes.revert();
    }
  }

  protected key(event: KeyboardEvent, side: Appearance, name: string, index: number): void {
    if (event.key === "Enter" || event.key === " ") {
      this.save(side, name);
      event.preventDefault();
      return;
    }
    const last = this.groups()[side].length - 1;
    const target =
      event.key === "ArrowDown"
        ? Math.min(index + 1, last)
        : event.key === "ArrowUp"
          ? Math.max(index - 1, 0)
          : event.key === "Home"
            ? 0
            : event.key === "End"
              ? last
              : null;
    if (target === null) return;
    event.preventDefault();
    const options = (
      event.currentTarget as HTMLElement
    ).parentElement?.querySelectorAll<HTMLElement>('[role="option"]');
    options?.[target]?.focus();
  }

  protected readonly soundKinds: readonly { id: SoundKind; label: string }[] = [
    { id: "blocked", label: "Sound when blocked" },
    { id: "done", label: "Sound when done" },
  ];
  protected readonly soundProblem = this.sounds.problem;

  protected soundOn(kind: SoundKind): boolean {
    return this.settings().sounds[kind] !== false;
  }

  protected soundFile(kind: SoundKind): string {
    const v = this.settings().sounds[kind];
    return typeof v === "string" ? v : "";
  }

  /** The switch: on writes `true` (the built-in tone), off writes `false`; either drops a file path, which is typed again. */
  protected setSoundOn(kind: SoundKind, event: Event): void {
    const on = (event.target as HTMLInputElement).checked;
    void this.store.setSound(kind, on);
  }

  /** The file field: a path sets it (and turns the sound on), empty is the built-in tone. */
  protected setSoundFile(kind: SoundKind, event: Event): void {
    const path = (event.target as HTMLInputElement).value.trim();
    void this.store.setSound(kind, path === "" ? this.soundOn(kind) : path);
  }

  protected testSound(kind: SoundKind): void {
    void this.sounds.test(kind);
  }
}
