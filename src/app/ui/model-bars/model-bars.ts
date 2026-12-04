import { ChangeDetectionStrategy, Component, Input } from "@angular/core";
import type { ModelTier } from "../../core/model-tier";

/**
 * The model tier of an agent as three bars of rising height (#1397): filled bars for the tier,
 * outlined ones for the rest, so it reads without color. Information only; the accessible name is
 * on the kind icon beside it, the hover text is an `hx-tooltip` set by the caller.
 */
@Component({
  selector: "app-model-bars",
  host: { "aria-hidden": "true" },
  templateUrl: "./model-bars.html",
  styles: `
    :host {
      display: inline-flex;
      flex: none;
      width: 10px;
      height: 10px;
      color: var(--h-text-muted-color, currentColor);
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ModelBars {
  @Input({ required: true }) tier!: ModelTier;
  protected readonly bars = [1, 2, 3] as const;
}
