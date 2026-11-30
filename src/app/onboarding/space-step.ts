import { ChangeDetectionStrategy, Component, computed, inject } from "@angular/core";
import { SpacesStore } from "../core/spaces-store";
import { UiState } from "../core/ui-state";
import { lastSpace } from "./onboarding";

/** Setup step `space`: what finishing opens. The buttons are the dialog's; writes no setting. */
@Component({
  selector: "app-space-step",
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./space-step.html",
  styleUrl: "./step.css",
})
export class SpaceStep {
  private readonly store = inject(SpacesStore);
  private readonly ui = inject(UiState);

  /** The label of the space "Finish" opens; `null` without spaces (the start page). */
  protected readonly space = computed(() => {
    const spaces = this.store.all().spaces;
    const id = lastSpace(spaces, this.ui.recentSpaces());
    return spaces.find((s) => s.space_id === id)?.label ?? null;
  });
}
