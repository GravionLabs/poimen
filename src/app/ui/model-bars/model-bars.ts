import { ChangeDetectionStrategy, Component, Input } from "@angular/core";
import type { ModelTier } from "../../core/model-tier";

/**
 * The model tier of an agent as three bars of rising height (#1397): filled bars for the tier,
 * outlined ones for the rest, so it reads without color. Information only; the accessible name is
 * on the kind icon beside it, `label` is the hover text.
 */
@Component({
  selector: "app-model-bars",
  host: { "[attr.title]": "label || null", "aria-hidden": "true" },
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
  @Input() label = "";
  protected readonly bars = [1, 2, 3] as const;
}
