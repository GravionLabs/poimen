import { ChangeDetectionStrategy, Component, inject, signal } from "@angular/core";
import { HxButton, HxMessage } from "@gravionlabs/helix-ui";
import { SandboxSetup } from "../core/sandbox-setup";
import { planScript, sizeText } from "../core/server-install";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { INSTALL_DIALOG_STYLES } from "../machines-page/install-dialog-styles";

const ICON = { pending: "·", running: "…", ok: "✓", failed: "✕" } as const;

/**
 * The confirmation of "Set up sandbox…" on a machine (ADR 0044): the archive, its checksum, the
 * directory and the exact commands. Cancel has the focus; nothing is written on the machine before
 * "Set up on <machine>" is pressed.
 */
@Component({
  selector: "app-sandbox-setup-dialog",
  imports: [DialogShell, HxButton, HxMessage],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./sandbox-setup-dialog.html",
  styles: INSTALL_DIALOG_STYLES,
})
export class SandboxSetupDialog {
  protected readonly sandbox = inject(SandboxSetup);
  protected readonly copied = signal(false);
  protected readonly script = planScript;
  protected readonly size = sizeText;
  protected readonly icon = (status: keyof typeof ICON): string => ICON[status];

  protected copy(text: string): void {
    void Promise.resolve(navigator.clipboard?.writeText(text)).then(() => {
      this.copied.set(true);
      setTimeout(() => this.copied.set(false), 2000);
    });
  }
}
