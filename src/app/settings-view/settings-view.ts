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
import { HxButton, HxInput, HxTag, HxField, HxMessage, HxSwitch } from "@gravionlabs/helix-ui";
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
import { WorkspaceSettings } from "./workspace-settings";
import { MachinesPage } from "../machines-page/machines-page";
import { NotificationsPage } from "./notifications-page";
import { SettingsImportPanel } from "./settings-import-panel";
import { SettingsTransfer } from "../core/settings-transfer";

/**
 * The settings view (an editor tab): hosts `hx-settings-view` (search, tree, breadcrumb) on the page and
 * the collapsed groups of `UiState`, and renders the Backend and General pages as custom items
 * (settings-pages.ts); the Workspace pages are `app-workspace-settings`.
 */
@Component({
  selector: "app-settings-view",
  imports: [
    HxSettingsView,
    AppearanceSettings,
    WorkspaceSettings,
    HxButton,
    HxTag,
    MachinesPage,
    NotificationsPage,
    SettingsImportPanel,
    HxInput,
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
  @ViewChild("content", { static: true })
  private content!: TemplateRef<unknown>;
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

  protected exportSettings(): void {
    void this.transfer.export();
  }

  protected importSettings(): void {
    void this.transfer.choose("all");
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
