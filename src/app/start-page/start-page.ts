import { ChangeDetectionStrategy, Component, computed, inject } from "@angular/core";
import { HxButton } from "@gravionlabs/helix-ui";
import { CommandPalette } from "../core/command-palette";
import { EditorTabs } from "../core/editor-tabs";
import { Keymap } from "../core/keymap";
import { SpaceActions } from "../core/space-actions";
import { TaskStarter } from "../core/task-start";
import { TauriBridge } from "../core/tauri";

/** The editor area while there are no spaces: the ways to get the first one (#1444). */
@Component({
  selector: "app-start-page",
  imports: [HxButton],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./start-page.html",
  styleUrl: "./start-page.css",
})
export class StartPage {
  private readonly bridge = inject(TauriBridge);
  private readonly spaces = inject(SpaceActions);
  private readonly tasks = inject(TaskStarter);
  private readonly palette = inject(CommandPalette);
  private readonly editor = inject(EditorTabs);
  private readonly keymap = inject(Keymap);

  /** Shortcut of the command palette; empty when unbound. */
  protected readonly paletteKeys = computed(() => this.keymap.label("commandPalette"));

  /** Picks a directory and opens the space dialog on it (label, template and trust as usual). */
  protected async addRepository(): Promise<void> {
    const dir = await this.pick("Add repository");
    if (dir) this.spaces.ask(dir);
  }

  protected newSpace(): void {
    this.spaces.ask();
  }

  /** Without a space there is no active repository: pick one, then the issue picker. */
  protected async startTask(): Promise<void> {
    const dir = await this.pick("Start task");
    if (dir) await this.tasks.start(dir);
  }

  /** The agent hooks and the MCP server, set up on the Server settings page. */
  protected openSetup(): void {
    this.editor.openSettings("server");
  }

  protected openPalette(): void {
    this.palette.open();
  }

  /** The native folder dialog; `null` when cancelled or when it fails (a toast says why). */
  private async pick(action: string): Promise<string | null> {
    try {
      return await this.bridge.pickDirectory();
    } catch (err) {
      this.spaces.fail(`${action}: ${String(err)}`);
      return null;
    }
  }
}
