import { ChangeDetectionStrategy, Component, TemplateRef, inject } from "@angular/core";
import { Keymap } from "../core/keymap";
import { UiState } from "../core/ui-state";
import { HxActivityBar, type HxActivityBarItem } from "@gravionlabs/helix-desktop";

/** The id of the one item; #1632 adds one per view. */
export const PROJECT_ITEM_ID = "project";

/**
 * The rail at the right window edge (#1562): always visible, smaller than the left activity bar.
 * Its item marks only while the Project panel is open; a click shows or collapses the panel.
 */
@Component({
  selector: "app-project-rail",
  imports: [HxActivityBar],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./project-rail.html",
  styleUrl: "./project-rail.css",
})
export class ProjectRail {
  protected readonly ui = inject(UiState);
  private readonly keymap = inject(Keymap);
  protected readonly projectId = PROJECT_ITEM_ID;

  /** The tooltip names the shortcut while one is bound. */
  protected items(icon: TemplateRef<unknown>): HxActivityBarItem[] {
    const shortcut = this.keymap.label("toggleSpacePanel");
    return [
      {
        id: PROJECT_ITEM_ID,
        label: shortcut ? `Project (${shortcut})` : "Project",
        icon,
        position: "top",
      },
    ];
  }
}
