import { HxCheckbox, HxMessage, HxTag } from "@gravionlabs/helix-ui";
import { ChangeDetectionStrategy, Component, DestroyRef, computed, inject } from "@angular/core";
import { Schedules } from "../core/schedules";
import {
  commandSchedules,
  lastResultText,
  nextRunText,
  scheduleRootKey,
  scriptNextText,
  scriptScheduleStates,
} from "../core/schedules-model";

/**
 * Settings page "Schedules" (#1000): the schedules of the user config with their next run and
 * last result and a switch per schedule. The global pause is a toggle item of the page
 * (workspace-settings.ts).
 */
@Component({
  selector: "app-schedules-editor",
  imports: [HxCheckbox, HxMessage, HxTag],
  templateUrl: "./schedules-editor.html",
  styleUrls: ["./editor-base.css"],
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class SchedulesEditor {
  private readonly schedules = inject(Schedules);

  protected readonly rows = computed(() => {
    const list = this.schedules.list();
    // A script schedule's switch is `triggers.disabledScripts`, not `schedules[]` (#1358).
    return commandSchedules(list).map((s) => ({
      ...s,
      next: nextRunText(s, list.paused),
      result: lastResultText(s.last),
    }));
  });
  /** The agent scripts with a schedule, by script, with the switch of `triggers.disabledScripts`. */
  protected readonly scriptRows = computed(() => {
    const list = this.schedules.list();
    // A machine's script (#1599) is switched under `<machine>::<root>`.
    return scriptScheduleStates(list).map((s) => ({
      ...s,
      switchRoot: scheduleRootKey(s),
      where: s.machine === undefined ? s.root : `${s.root} on ${s.machine}`,
      next: scriptNextText(s, list.paused),
      result: lastResultText(s.last),
    }));
  });
  protected readonly error = this.schedules.error;

  constructor() {
    this.schedules.watch(inject(DestroyRef));
  }

  /** Writes a checkbox; one that was not written goes back to what the config says. */
  protected async toggle(key: string, event: Event): Promise<void> {
    const box = event.target as HTMLInputElement;
    const checked = box.checked;
    if (!(await this.schedules.setEnabled(key, checked))) box.checked = !checked;
  }

  /** The switch of a script schedule: the config, not the script file (#1358). */
  protected async toggleScript(root: string, path: string, event: Event): Promise<void> {
    const box = event.target as HTMLInputElement;
    const checked = box.checked;
    if (!(await this.schedules.setScriptEnabled(root, path, checked))) box.checked = !checked;
  }
}
