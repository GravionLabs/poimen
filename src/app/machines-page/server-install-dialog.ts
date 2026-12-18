import { ChangeDetectionStrategy, Component, inject, signal } from "@angular/core";
import { HxButton, HxMessage } from "@gravionlabs/helix-ui";
import { ServerInstall, planScript, sizeText } from "../core/server-install";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { INSTALL_DIALOG_STYLES } from "./install-dialog-styles";

const ICON = { pending: "·", running: "…", ok: "✓", failed: "✕" } as const;

/**
 * The confirmation of "Install server…" / "Update server…" (ADR 0013, #865): the machine, the
 * versions, the target path and the exact commands. Cancel has the focus; nothing runs on the
 * machine before "Install on <machine>" is pressed. Progress is per step; a failed step shows
 * ssh's output.
 */
@Component({
  selector: "app-server-install-dialog",
  imports: [DialogShell, HxButton, HxMessage],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./server-install-dialog.html",
  styles: INSTALL_DIALOG_STYLES,
})
export class ServerInstallDialog {
  protected readonly install = inject(ServerInstall);
  protected readonly copied = signal(false);
  protected readonly script = planScript;
  protected readonly size = sizeText;
  protected readonly icon = (status: keyof typeof ICON): string => ICON[status];

  /** Whether the terminals note applies: before and while the install, not afterwards. */
  protected installable(phase: string): boolean {
    return phase === "confirm" || phase === "running";
  }

  protected copy(text: string): void {
    void Promise.resolve(navigator.clipboard?.writeText(text)).then(() => {
      this.copied.set(true);
      setTimeout(() => this.copied.set(false), 2000);
    });
  }
}
