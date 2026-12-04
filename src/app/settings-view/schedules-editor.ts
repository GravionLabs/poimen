import { HxCheckbox, HxMessage } from "@gravionlabs/helix-ui";
import { ChangeDetectionStrategy, Component, DestroyRef, computed, inject } from "@angular/core";
import { Schedules } from "../core/schedules";
import { commandSchedules, lastResultText, nextRunText } from "../core/schedules-model";

/**
 * Settings page "Schedules" (#1000): the schedules of the user config with their next run and
 * last result and a switch per schedule. The global pause is a toggle item of the page
 * (workspace-settings.ts).
 */
@Component({
  selector: "app-schedules-editor",
  imports: [HxCheckbox, HxMessage],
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
}
