import { ChangeDetectionStrategy, Component, HostListener, inject } from "@angular/core";
import { HxButton, HxCheckbox, HxMessage } from "@gravionlabs/helix-ui";
import { LoadingRows } from "../ui/loading/loading-rows";
import { AzureWorkItems } from "./azure-work-items";

/** The Azure DevOps work items below the issues (#1848). */
@Component({
  selector: "app-azure-work-items",
  imports: [HxButton, HxCheckbox, HxMessage, LoadingRows],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./azure-work-items-section.html",
  styleUrl: "./azure-work-items-section.css",
})
export class AzureWorkItemsSection {
  protected readonly work = inject(AzureWorkItems);

  constructor() {
    void this.work.load(false);
  }

  @HostListener("window:focus")
  protected onFocus(): void {
    void this.work.load(false);
  }

  protected setMine(event: Event): void {
    this.work.mine.set((event.target as HTMLInputElement).checked);
  }
}
