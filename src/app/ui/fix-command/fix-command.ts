import { ChangeDetectionStrategy, Component, Input, signal } from "@angular/core";
import { HxButton } from "@gravionlabs/helix-ui";

/**
 * A command that fixes a finding, as a code block with Copy. poimen only shows it; it never runs
 * it.
 */
@Component({
  selector: "app-fix-command",
  imports: [HxButton],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./fix-command.html",
  styles: `
    :host {
      display: flex;
      align-items: flex-start;
      gap: var(--h-space-2);
      min-width: 0;
    }
    .fix {
      user-select: all;
      flex: 1;
      min-width: 0;
      margin: 0;
      padding: var(--h-space-1) var(--h-space-2);
      overflow-x: auto;
      border: 1px solid var(--h-content-border-color);
      border-radius: 4px;
    }
  `,
})
export class FixCommand {
  @Input({ required: true }) command = "";
  /** The accessible name of Copy when the page has more than one; else its text. */
  @Input() label: string | null = null;
  protected readonly copied = signal(false);

  protected copy(): void {
    void Promise.resolve(navigator.clipboard?.writeText(this.command)).then(() => {
      this.copied.set(true);
      setTimeout(() => this.copied.set(false), 2000);
    });
  }
}
