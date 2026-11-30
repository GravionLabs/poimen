import { ChangeDetectionStrategy, Component } from "@angular/core";

/** What installing the agent integration does; shown by the hooks dialog and the setup. */
@Component({
  selector: "app-hooks-info",
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./hooks-info.html",
})
export class HooksInfo {}
