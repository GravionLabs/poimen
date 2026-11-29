import {
  ChangeDetectionStrategy,
  Component,
  computed,
  DestroyRef,
  inject,
  type TemplateRef,
  ViewChild,
} from "@angular/core";
import { HxSettingsRegistry, HxSettingsView } from "@gravionlabs/helix-desktop";
import { HxButton, HxMessage } from "@gravionlabs/helix-ui";
import { SettingsStore } from "../core/settings";
import { UiState } from "../core/ui-state";
import { registerSettingsPages } from "./settings-pages";
import { AppearanceSettings } from "./appearance-settings";
import { BackendSettings } from "./backend-settings";
import { WorkspaceSettings } from "./workspace-settings";
import { SettingsImportPanel } from "./settings-import-panel";
import { SettingsTransfer } from "../core/settings-transfer";

/**
 * The settings view (an editor tab): hosts `hx-settings-view` (search, tree, breadcrumb) on the page and
 * the collapsed groups of `UiState`, and renders the General page as a custom item (settings-pages.ts);
 * the Workspace pages are `app-workspace-settings`, the Backend pages `app-backend-settings`.
 */
@Component({
  selector: "app-settings-view",
  imports: [
    HxSettingsView,
    AppearanceSettings,
    WorkspaceSettings,
    BackendSettings,
    HxButton,
    SettingsImportPanel,
    HxMessage,
  ],
  templateUrl: "./settings-view.html",
  styleUrl: "./settings-view.css",
  host: { class: "settings-root" },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class SettingsView {
  private readonly store = inject(SettingsStore);
  private readonly ui = inject(UiState);
  protected readonly transfer = inject(SettingsTransfer);
  protected readonly writeError = this.store.writeError;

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

  protected selectPage(id: string): void {
    this.ui.selectSettingsPage(id);
  }

  protected setCollapsed(ids: readonly string[]): void {
    this.ui.setSettingsCollapsed(ids);
  }

  constructor() {
    inject(DestroyRef).onDestroy(registerSettingsPages(this.registry, () => this.content));
  }

  protected exportSettings(): void {
    void this.transfer.export();
  }

  protected importSettings(): void {
    void this.transfer.choose("all");
  }
}
