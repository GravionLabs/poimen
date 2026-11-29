import {
  ChangeDetectionStrategy,
  Component,
  computed,
  DestroyRef,
  effect,
  inject,
  signal,
  type TemplateRef,
  untracked,
  ViewChild,
} from "@angular/core";
import { HxSettingsRegistry, HxSettingsView } from "@gravionlabs/helix-desktop";
import {
  appearance,
  pickSchemeName,
  type Appearance,
  type ColorScheme,
} from "../core/color-scheme";
import {
  HxButton,
  HxCheckbox,
  HxInput,
  HxSelectButton,
  HxTag,
  HxField,
  HxMessage,
  HxSwitch,
} from "@gravionlabs/helix-ui";
import { ColorSchemeService } from "../core/color-scheme-service";
import {
  defaultTerminalFontFamily,
  defaultTerminalFontSize,
  parseHarnesses,
  parseAgentActions,
  type AgentAction,
  SettingsStore,
  type ColorSchemeSetting,
  type HarnessInfo,
  type SoundKind,
  type ThemeSetting,
} from "../core/settings";
import { Sounds } from "../core/sounds";
import { HOOK_AGENT_KINDS, agentSupport } from "../core/backend";
import { HooksOffer, agentName, installAction, stateTag } from "../core/hooks-offer";
import { ServerRestart } from "../core/server-restart";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { UiState } from "../core/ui-state";
import { UserSchemes } from "../core/user-schemes";
import { registerSettingsPages } from "./settings-pages";
import {
  COMMON_MONO_FONTS,
  COMMON_UI_FONTS,
  MAX_TERMINAL_FONT_SIZE,
  MAX_UI_FONT_SIZE,
  MIN_TERMINAL_FONT_SIZE,
  MIN_UI_FONT_SIZE,
} from "../core/ui-font";
import { MachinesPage } from "../machines-page/machines-page";
import { LayoutsEditor } from "./layouts-editor";
import { ShortcutsEditor } from "./shortcuts-editor";
import { PaletteEditor } from "./palette-editor";
import { SchedulesEditor } from "./schedules-editor";
import { NotificationsPage } from "./notifications-page";
import { SnippetsEditor } from "./snippets-editor";
import { SpaceTemplatesEditor } from "./space-templates-editor";
import { SettingsImportPanel } from "./settings-import-panel";
import { SettingsTransfer } from "../core/settings-transfer";

export type SchemeMode = "single" | "pair";

/** The scheme used for a side of a pair that has none yet. */
const DEFAULT_SIDE: Record<Appearance, string> = { light: "poimen-light", dark: "poimen-dark" };

export const THEME_CHOICES: readonly { value: ThemeSetting; label: string }[] = [
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
  { value: "system", label: "System" },
];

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

/** `list` with the item at `index` moved by `delta` places (clamped); a copy. */
export function moved<T>(list: readonly T[], index: number, delta: number): T[] {
  const next = [...list];
  const target = Math.min(Math.max(index + delta, 0), next.length - 1);
  const [item] = next.splice(index, 1);
  next.splice(target, 0, item);
  return next;
}

const WINDOWS_ABSOLUTE = /^[A-Za-z]:[\\/]/;

/**
 * `path` as the backend stores it: below `home` as `~` or `~/…`, without a trailing slash. With a
 * Windows home (`C:\Users\me`) both separators match and the comparison ignores case.
 */
function tilded(path: string, home: string | null): string {
  const windows = !!home && WINDOWS_ABSOLUTE.test(home);
  const norm = (s: string) => {
    const n = windows ? s.replaceAll("\\", "/") : s;
    return n.length > 1 ? n.replace(/\/+$/, "") : n;
  };
  const p = norm(path);
  const h = home ? norm(home) : home;
  if (!h) return p;
  const same = (a: string, b: string) => (windows ? a.toLowerCase() === b.toLowerCase() : a === b);
  if (same(p, h)) return "~";
  const head = p.slice(0, h.length + 1);
  return same(head, `${h}/`) ? `~${p.slice(h.length)}` : p;
}

/** `roots` with `dir` appended, unless it is already listed (`~/…` and absolute spellings match). */
export function withRoot(
  roots: readonly string[],
  dir: string,
  home: string | null = null,
): string[] {
  const seen = roots.map((r) => tilded(r, home));
  return seen.includes(tilded(dir, home)) ? [...roots] : [...roots, dir];
}

/**
 * The settings view (an editor tab): hosts `hx-settings-view` (search, tree, breadcrumb) on the page and
 * the collapsed groups of `UiState`, and renders the current pages as custom items (settings-pages.ts).
 */
@Component({
  selector: "app-settings-view",
  imports: [
    HxSettingsView,
    HxButton,
    HxSelectButton,
    HxTag,
    MachinesPage,
    LayoutsEditor,
    ShortcutsEditor,
    PaletteEditor,
    SchedulesEditor,
    SnippetsEditor,
    NotificationsPage,
    SpaceTemplatesEditor,
    SettingsImportPanel,
    HxInput,
    HxCheckbox,
    HxField,
    HxMessage,
    HxSwitch,
  ],
  templateUrl: "./settings-view.html",
  styleUrl: "./settings-view.css",
  host: { class: "settings-root" },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class SettingsView {
  private readonly store = inject(SettingsStore);
  private readonly schemes = inject(ColorSchemeService);
  private readonly user = inject(UserSchemes);
  private readonly bridge = inject(TauriBridge);
  private readonly ui = inject(UiState);
  protected readonly hooks = inject(HooksOffer);
  protected readonly serverRestart = inject(ServerRestart);
  private readonly spacesStore = inject(SpacesStore);
  protected readonly stateTag = stateTag;
  protected readonly installAction = installAction;
  protected readonly serverInfo = this.spacesStore.info;
  protected readonly serverState = this.spacesStore.backend;
  protected readonly socketPath = signal("");
  protected readonly logPath = signal("");
  private readonly sounds = inject(Sounds);
  protected readonly transfer = inject(SettingsTransfer);
  protected readonly agentName = agentName;
  protected readonly agentSupport = agentSupport;
  protected readonly agentKinds = HOOK_AGENT_KINDS;

  private readonly registry = inject(HxSettingsRegistry);
  /**
   * Renders a page; the item it gets has the page id. A static query: `hx-settings-view` reads it in the
   * first change detection, before a signal query has a value.
   */
  @ViewChild("content", { static: true }) private content!: TemplateRef<unknown>;
  /** The page id for `hx-settings-view`: retired and unknown ids are resolved there, and kept. */
  protected readonly page = computed(() => this.ui.settingsPage() ?? "");
  protected readonly collapsed = computed(() => [...this.ui.settingsCollapsed()]);
  /** The id of the page shown. */
  private readonly currentId = computed(() => this.registry.resolve(this.page())?.id);

  protected selectPage(id: string): void {
    this.ui.selectSettingsPage(id);
  }

  protected setCollapsed(ids: readonly string[]): void {
    this.ui.setSettingsCollapsed(ids);
  }

  protected readonly harnesses = signal<HarnessInfo[]>([]);
  protected readonly agentActions = signal<AgentAction[]>([]);

  constructor() {
    inject(DestroyRef).onDestroy(registerSettingsPages(this.registry, () => this.content));
    effect(() => {
      if (this.currentId() === "server") {
        untracked(() => {
          void this.hooks.refresh();
          this.bridge
            .invoke<string>("server_socket_path")
            .then((path) => this.socketPath.set(path ?? ""))
            .catch(() => this.socketPath.set(""));
          this.bridge
            .invoke<string>("server_log_path")
            .then((path) => this.logPath.set(path ?? ""))
            .catch(() => this.logPath.set(""));
        });
      }
    });
    // The harnesses come from config.json, so they are read again when the settings change.
    effect(() => {
      this.settings();
      void this.bridge
        .invoke<unknown>("get_harnesses")
        .then((raw) => this.harnesses.set(parseHarnesses(raw)))
        .catch(() => this.harnesses.set([]));
      void this.bridge
        .invoke<unknown>("get_agent_actions", { root: null })
        .then((raw) => this.agentActions.set(parseAgentActions(raw)))
        .catch(() => this.agentActions.set([]));
    });
  }

  protected readonly themeChoices = THEME_CHOICES;
  protected readonly settings = this.store.settings;
  protected readonly groups = computed(() => groupSchemes(this.user.registry()));
  protected readonly sides: readonly Appearance[] = ["dark", "light"];
  protected readonly mode = computed<SchemeMode>(() =>
    typeof this.settings().colorSchema === "object" ? "pair" : "single",
  );
  /** A saved single scheme fixes light or dark, so the appearance has no effect. */
  protected readonly appearanceFixed = computed(
    () => this.mode() === "single" && this.settings().colorSchema !== null,
  );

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

  protected setTheme(theme: ThemeSetting): void {
    void this.store.setTheme(theme);
  }

  protected readonly writeError = this.store.writeError;

  /** Adds a folder chosen in the native picker to `explorer.roots`. */
  protected async addRoot(): Promise<void> {
    const dir = await this.bridge.pickDirectory();
    if (dir)
      await this.store.setExplorerRoots(
        withRoot(this.settings().explorerRoots, dir, this.settings().home),
      );
  }

  protected removeRoot(index: number): void {
    const roots = this.settings().explorerRoots;
    if (roots.length > 1) void this.store.setExplorerRoots(roots.filter((_, i) => i !== index));
  }

  protected moveRoot(index: number, delta: number): void {
    void this.store.setExplorerRoots(moved(this.settings().explorerRoots, index, delta));
  }

  /** The repositories whose project file is trusted, sorted. */
  protected readonly trustedRoots = computed(() =>
    Object.keys(this.settings().trustedProjects).sort((a, b) => a.localeCompare(b)),
  );

  protected revokeProject(root: string): void {
    void this.store.revokeProject(root);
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
    void this.store.setSound(kind, on ? true : false);
  }

  /** The file field: a path sets it (and turns the sound on), empty is the built-in tone. */
  protected setSoundFile(kind: SoundKind, event: Event): void {
    const path = (event.target as HTMLInputElement).value.trim();
    void this.store.setSound(kind, path === "" ? this.soundOn(kind) : path);
  }

  protected testSound(kind: SoundKind): void {
    void this.sounds.test(kind);
  }

  protected exportSettings(): void {
    void this.transfer.export();
  }

  protected importSettings(): void {
    void this.transfer.choose("all");
  }

  protected setShowHidden(event: Event): void {
    void this.store.setExplorerShowHidden((event.target as HTMLInputElement).checked);
  }

  protected setHistory(field: "enabled" | "perTerminalMib" | "totalMib", event: Event): void {
    const input = event.target as HTMLInputElement;
    const current = this.settings().terminalHistory;
    const next =
      field === "enabled"
        ? { ...current, enabled: input.checked }
        : { ...current, [field]: Number(input.value) };
    void this.store.setTerminalHistory(next).then((ok) => {
      if (!ok && field !== "enabled") input.value = String(current[field]);
    });
  }

  protected setKeepAwake(event: Event): void {
    void this.store.setKeepAwake((event.target as HTMLInputElement).checked);
  }

  protected setClassicRenderer(event: Event): void {
    void this.store.setClaudeClassicRenderer((event.target as HTMLInputElement).checked);
  }

  protected readonly monoFonts = COMMON_MONO_FONTS;
  protected readonly uiFonts = COMMON_UI_FONTS;
  protected readonly uiSizeRange = [MIN_UI_FONT_SIZE, MAX_UI_FONT_SIZE] as const;
  /** The effective default terminal font, shown as placeholder and reset target. */
  protected readonly defaultTerminalFont = defaultTerminalFontFamily(
    getComputedStyle(document.documentElement).getPropertyValue("--font-mono").trim(),
  );
  protected readonly defaultTerminalSize = defaultTerminalFontSize();
  protected readonly terminalSizeRange = [MIN_TERMINAL_FONT_SIZE, MAX_TERMINAL_FONT_SIZE] as const;

  protected setFont(which: "terminal" | "ui", event: Event): void {
    const value = (event.target as HTMLInputElement).value;
    void (which === "terminal"
      ? this.store.setTerminalFontFamily(value)
      : this.store.setUiFontFamily(value));
  }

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

  protected readonly modeChoices: readonly { value: SchemeMode; label: string }[] = [
    { value: "single", label: "Single scheme" },
    { value: "pair", label: "Light/dark pair" },
  ];

  protected setMode(mode: SchemeMode): void {
    const schema = this.settings().colorSchema;
    if (mode === "pair" && typeof schema !== "object") {
      const scheme = typeof schema === "string" ? this.user.registry().get(schema) : undefined;
      void this.store.setColorSchema(pairOf(schema, scheme ? appearance(scheme) : "dark"));
    } else if (mode === "single" && typeof schema === "object" && schema !== null) {
      const picked = pickSchemeName(schema, this.settings().theme, this.systemDark());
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

  private systemDark(): boolean {
    return typeof matchMedia === "function" && matchMedia("(prefers-color-scheme: dark)").matches;
  }
}
