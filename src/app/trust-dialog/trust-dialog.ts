import { ChangeDetectionStrategy, Component, inject } from "@angular/core";
import { ScriptRuns } from "../core/script-runs";
import { scheduleTime } from "../core/schedules-model";
import type { TrustAnswer, TriggerAsk } from "../core/scripts";
import { SpaceActions } from "../core/space-actions";
import { hasHiddenCharacters, visibleText } from "../core/visible-text";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { HxButton, HxMessage } from "@gravionlabs/helix-ui";

/**
 * Asks whether to trust the project file of a repository before its commands run. Lists every
 * command of the file; nothing was created or run yet. The script variant (#1094, ADR 0019) asks
 * the same for one project agent script and shows its frontmatter and prompt as one read of the
 * file, the read whose hash a yes stores. For a script with `triggers` it also asks the schedule
 * consent of ADR 0020 (#1357): the schedule, the statement and the tools of a triggered run, with
 * "Trust for manual runs only" as a choice of its own.
 */
@Component({
  selector: "app-trust-dialog",
  imports: [DialogShell, HxButton, HxMessage],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./trust-dialog.html",
  styleUrl: "./trust-dialog.css",
})
export class TrustDialog {
  protected readonly actions = inject(SpaceActions);
  protected readonly scripts = inject(ScriptRuns);

  /** Untrusted text of the repository, with what the user would not see as escapes. */
  protected readonly visible = visibleText;

  /** Whether any text of the question holds such characters. */
  protected hidden(question: object): boolean {
    return Object.values(question).some((v) =>
      typeof v === "string"
        ? hasHiddenCharacters(v)
        : typeof v === "object" && v !== null && this.hidden(v),
    );
  }

  protected answerScript(answer: TrustAnswer): void {
    void this.scripts.answerTrust(answer);
  }

  /**
   * `0 9 * * * (UTC)`, then the next run or why the trigger cannot be read; a GitHub trigger in
   * words (#1842), then why it does not run.
   */
  protected trigger(t: TriggerAsk): string {
    if (t.github) return t.error ? `${t.github}: ${t.error}` : t.github;
    if (!t.cron && t.error) return t.error;
    const when = t.error ?? (t.nextMs === null ? "never" : `next ${scheduleTime(t.nextMs)}`);
    return `${t.cron} (${t.timezone}): ${when}`;
  }

  protected answer(answer: "trust" | "without" | "cancel"): void {
    void this.actions.answerTrust(answer);
  }
}
