import { ChangeDetectionStrategy, Component, Injector, inject, output } from "@angular/core";
import { HxButton } from "@gravionlabs/helix-ui";
import { AgentGrants } from "../core/agent-grants";
import { NotificationCenter, type NotificationEntry } from "../core/notification-center";
import { PrWatch } from "../core/pr-watch";
import { TauriBridge } from "../core/tauri";
import { isGithubUrl } from "../github/pulls";
import { SafeOutputs } from "../safe-outputs-dialog/safe-outputs";

/** Local time of day of a notification. */
export function notificationTime(time: number): string {
  return new Date(time).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}

/** Sidebar view: recent agent status changes of all spaces, newest first. */
@Component({
  imports: [HxButton],
  selector: "app-notifications",
  templateUrl: "./notifications.html",
  styleUrl: "./notifications.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class Notifications {
  protected readonly center = inject(NotificationCenter);
  protected readonly grants = inject(AgentGrants);
  private readonly injector = inject(Injector);
  /** An entry was clicked: open the tab of its pane. */
  readonly paneChosen = output<string>();
  /** An entry of a run was clicked: reveal its repository in the Runs view. */
  readonly runChosen = output<{ root: string; machine?: string }>();
  protected readonly timeOf = notificationTime;

  /** The names of a grant's spaces, for one line. */
  protected spaceNames(spaces: readonly { name: string }[]): string {
    return spaces.map((s) => s.name).join(", ");
  }

  /** The "Fix checks" button of a failed result: starts the action, opens nothing else. */
  protected fixChecks(entry: NotificationEntry): void {
    this.center.markRead(entry.id);
    if (entry.checks) void this.injector.get(PrWatch).fixChecks(entry.checks);
  }

  /** The "Resolve conflicts" button of a conflict: starts the action, opens nothing else. */
  protected resolveConflicts(entry: NotificationEntry): void {
    this.center.markRead(entry.id);
    if (entry.conflict) void this.injector.get(PrWatch).resolveConflicts(entry.conflict);
  }

  protected choose(entry: NotificationEntry): void {
    this.center.markRead(entry.id);
    if (entry.safeOutputs) {
      const { run, dir } = entry.safeOutputs;
      void this.injector.get(SafeOutputs).show(run, dir);
    } else if (entry.url) {
      if (isGithubUrl(entry.url)) void this.injector.get(TauriBridge).openUrl(entry.url);
    } else if (entry.deliver) this.runChosen.emit(entry.deliver);
    else if (entry.paneId) this.paneChosen.emit(entry.paneId);
  }
}
