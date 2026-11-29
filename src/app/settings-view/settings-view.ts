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
  HxButton,
  HxCheckbox,
  HxInput,
  HxTag,
  HxField,
  HxMessage,
  HxSwitch,
} from "@gravionlabs/helix-ui";
import {
  parseHarnesses,
  parseAgentActions,
  type AgentAction,
  SettingsStore,
  type HarnessInfo,
} from "../core/settings";
import { HOOK_AGENT_KINDS, agentSupport } from "../core/backend";
import { HooksOffer, agentName, installAction, stateTag } from "../core/hooks-offer";
import { ServerRestart } from "../core/server-restart";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { UiState } from "../core/ui-state";
import { registerSettingsPages } from "./settings-pages";
import { AppearanceSettings } from "./appearance-settings";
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
    AppearanceSettings,
    HxButton,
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

  protected readonly settings = this.store.settings;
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
}
