import { ChangeDetectionStrategy, Component, inject } from "@angular/core";
import { ScriptRuns } from "../core/script-runs";
import { SpaceActions } from "../core/space-actions";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { HxButton } from "@gravionlabs/helix-ui";

/**
 * Asks whether to trust the project file of a repository before its commands run. Lists every
 * command of the file; nothing was created or run yet. The script variant (#1094, ADR 0019) asks
 * the same for one project agent script and shows its frontmatter and prompt as one read of the
 * file, the read whose hash a yes stores.
 */
@Component({
  selector: "app-trust-dialog",
  imports: [DialogShell, HxButton],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./trust-dialog.html",
  styleUrl: "./trust-dialog.css",
})
export class TrustDialog {
  protected readonly actions = inject(SpaceActions);
  protected readonly scripts = inject(ScriptRuns);

  protected answerScript(trust: boolean): void {
    void this.scripts.answerTrust(trust);
  }

  protected answer(answer: "trust" | "without" | "cancel"): void {
    void this.actions.answerTrust(answer);
  }
}
