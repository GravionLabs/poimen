import { ChangeDetectionStrategy, Component, computed, inject } from "@angular/core";
import { HxSettingsView } from "@gravionlabs/helix-app";
import { UiState } from "../core/ui-state";
import { AppearanceSettings } from "./appearance-settings";
import { BackendSettings } from "./backend-settings";
import { GeneralSettings } from "./general-settings";
import { SandboxSettings } from "./sandbox-settings";
import { WorkspaceSettings } from "./workspace-settings";

/**
 * The settings view (an editor tab): hosts `hx-settings-view` (search, tree, breadcrumb) on the page and
 * the collapsed groups of `UiState`. The pages are registered with `HxSettingsRegistry` by
 * `app-appearance-settings`, `app-workspace-settings`, `app-backend-settings`,
 * `app-sandbox-settings` and `app-general-settings`.
 */
@Component({
  selector: "app-settings-view",
  imports: [
    HxSettingsView,
    AppearanceSettings,
    WorkspaceSettings,
    BackendSettings,
    SandboxSettings,
    GeneralSettings,
  ],
  templateUrl: "./settings-view.html",
  styleUrl: "./settings-view.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class SettingsView {
  private readonly ui = inject(UiState);
  /** The page id for `hx-settings-view`: retired and unknown ids are resolved there, and kept. */
  protected readonly page = computed(() => this.ui.settingsPage() ?? "");
  protected readonly collapsed = computed(() => [...this.ui.settingsCollapsed()]);

  protected selectPage(id: string): void {
    this.ui.selectSettingsPage(id);
  }

  protected setCollapsed(ids: readonly string[]): void {
    this.ui.setSettingsCollapsed(ids);
  }
}
