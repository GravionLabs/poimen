import { ChangeDetectionStrategy, Component, DestroyRef, inject, signal } from "@angular/core";
import { HxButton, HxField, HxInput, HxMessage } from "@gravionlabs/helix-ui";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { LoadingRows } from "../ui/loading/loading-rows";
import { ItemOpener } from "./item-opener";

/**
 * "Open Item from Link…" (#2468): the field for the link, then what the link names and why it was
 * handed over. Cancel has the focus there: the link and the reason come from outside.
 */
@Component({
  selector: "app-item-dialog",
  imports: [DialogShell, LoadingRows, HxButton, HxField, HxInput, HxMessage],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./item-dialog.html",
  styles: `
    .item {
      display: grid;
      grid-template-columns: max-content 1fr;
      gap: var(--h-space-1) var(--h-space-3);
      margin: 0 0 var(--h-space-3);
    }

    dt,
    .note {
      color: var(--h-text-muted-color);
    }

    dd {
      min-width: 0;
      margin: 0;
      overflow-wrap: anywhere;
    }

    .reason {
      max-height: 30vh;
      margin: 0 0 var(--h-space-2);
      padding: var(--h-space-2);
      border: 1px solid var(--h-content-border-color);
      border-radius: var(--h-border-radius-sm);
      overflow: auto;
      overflow-wrap: anywhere;
      white-space: pre-wrap;
    }

    .problem {
      display: block;
      margin-bottom: var(--h-space-2);
    }
  `,
})
export class ItemDialog {
  protected readonly items = inject(ItemOpener);
  protected readonly link = signal("");

  constructor() {
    // The dialog is there from now on, so a link that waits can open it.
    const receiving = this.items.receive().catch(() => undefined);
    inject(DestroyRef).onDestroy(() => void receiving.then((stop) => stop?.()));
  }

  protected input(event: Event): void {
    this.link.set((event.target as HTMLInputElement).value);
  }

  protected async read(): Promise<void> {
    if (this.link().trim() === "") return;
    await this.items.submit(this.link());
    // Accepted: the next dialog starts empty.
    if (this.items.view()?.kind !== "ask") this.link.set("");
  }

  protected cancel(): void {
    this.link.set("");
    this.items.cancel();
  }
}
