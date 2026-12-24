import {
  afterNextRender,
  ChangeDetectionStrategy,
  Component,
  computed,
  DestroyRef,
  ElementRef,
  inject,
  Injector,
  signal,
} from "@angular/core";
import { HxSettingsView } from "@gravionlabs/helix-app";
import { HxButton } from "@gravionlabs/helix-ui";
import { UiState } from "../core/ui-state";
import { AppearanceSettings } from "./appearance-settings";
import { BackendSettings } from "./backend-settings";
import { GeneralSettings } from "./general-settings";
import { SandboxSettings } from "./sandbox-settings";
import { WorkspaceSettings } from "./workspace-settings";

/** Below this width of the view, the tree and the page do not fit beside each other. */
const NARROW_BELOW = 640;

/**
 * The settings view (an editor tab): hosts `hx-settings-view` (search, tree, breadcrumb) on the page and
 * the collapsed groups of `UiState`. The pages are registered with `HxSettingsRegistry` by
 * `app-appearance-settings`, `app-workspace-settings`, `app-backend-settings`,
 * `app-sandbox-settings` and `app-general-settings`.
 *
 * When the view itself is narrow it shows the list of pages or one page; the way back is the app's (as
 * `hx-settings-view` wants it) and sets the page to `""`.
 */
@Component({
  selector: "app-settings-view",
  imports: [
    HxSettingsView,
    HxButton,
    AppearanceSettings,
    WorkspaceSettings,
    BackendSettings,
    SandboxSettings,
    GeneralSettings,
  ],
  templateUrl: "./settings-view.html",
  styleUrl: "./settings-view.css",
  // The stylesheets of the pages reflow under this class (`:host-context`).
  host: { "[class.settings-narrow]": "narrow()" },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class SettingsView {
  private readonly ui = inject(UiState);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);
  private readonly injector = inject(Injector);
  /** The page id for `hx-settings-view`: retired and unknown ids are resolved there, and kept. */
  protected readonly page = computed(() => this.ui.settingsPage() ?? "");
  protected readonly collapsed = computed(() => [...this.ui.settingsCollapsed()]);
  protected readonly narrow = signal(false);
  /** The page the way back left, to show it again when the view gets wide. */
  private left: string | null = null;

  constructor() {
    const destroyRef = inject(DestroyRef);
    afterNextRender(() => {
      if (typeof ResizeObserver === "undefined") return;
      const observer = new ResizeObserver(() => this.measure());
      observer.observe(this.host.nativeElement);
      destroyRef.onDestroy(() => observer.disconnect());
      this.measure();
    });
  }

  protected selectPage(id: string): void {
    const fromList = this.narrow() && this.page() === "";
    this.ui.selectSettingsPage(id);
    // The row that was used is hidden with the list.
    if (fromList) this.focusAfterRender(".back-bar button");
  }

  protected back(): void {
    this.left = this.page();
    this.ui.selectSettingsPage("");
    this.focusAfterRender('input[type="search"]');
  }

  protected setCollapsed(ids: readonly string[]): void {
    this.ui.setSettingsCollapsed(ids);
  }

  private measure(): void {
    const width = this.host.nativeElement.clientWidth;
    // A hidden view has no width: keep what it had.
    if (width === 0) return;
    this.narrow.set(width < NARROW_BELOW);
    if (!this.narrow() && this.page() === "" && this.left) this.ui.selectSettingsPage(this.left);
  }

  private focusAfterRender(selector: string): void {
    afterNextRender(() => this.host.nativeElement.querySelector<HTMLElement>(selector)?.focus(), {
      injector: this.injector,
    });
  }
}
