import { ChangeDetectionStrategy, Component, computed, inject, signal } from "@angular/core";
import { HxButton, HxKbd } from "@gravionlabs/helix-ui";
import { CommandPalette } from "../core/command-palette";
import { EditorTabs } from "../core/editor-tabs";
import { Keymap } from "../core/keymap";
import { SpaceActions } from "../core/space-actions";
import { TaskStarter } from "../core/task-start";
import { TauriBridge } from "../core/tauri";

/** The editor area while there are no spaces: the ways to get the first one (#1444). */
@Component({
  selector: "app-start-page",
  imports: [HxButton, HxKbd],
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

  /** Keys of the command palette shortcut; empty when unbound. */
  protected readonly paletteKeys = computed(() => this.keymap.keys("commandPalette"));
  protected readonly paletteAria = computed(() => this.keymap.aria("commandPalette"));

  /** The started action that has not ended yet; both folder actions are blocked meanwhile. */
  protected readonly running = signal<"add" | "task" | null>(null);

  /** Picks a directory and opens the space dialog on it (label, template and trust as usual). */
  protected async addRepository(): Promise<void> {
    await this.once("add", async () => {
      const dir = await this.pick("Add repository");
      if (dir) this.spaces.ask(dir);
    });
  }

  protected newSpace(): void {
    this.spaces.ask();
  }

  /** Without a space there is no active repository: pick one, then the issue picker. */
  protected async startTask(): Promise<void> {
    await this.once("task", async () => {
      const dir = await this.pick("Start task");
      if (dir) await this.tasks.start(dir);
    });
  }

  /** The agent hooks and the MCP server, set up on the Server settings page. */
  protected openSetup(): void {
    this.editor.openSettings("server");
  }

  protected openPalette(): void {
    this.palette.open();
  }

  /** Runs `work` unless a folder action is still running. */
  private async once(action: "add" | "task", work: () => Promise<void>): Promise<void> {
    if (this.running()) return;
    this.running.set(action);
    try {
      await work();
    } finally {
      this.running.set(null);
    }
  }

  /** The native folder dialog; `null` when cancelled or when it fails (a toast says so). */
  private async pick(action: string): Promise<string | null> {
    try {
      return await this.bridge.pickDirectory();
    } catch {
      this.spaces.fail(`${action}: the folder picker did not open. Try again.`);
      return null;
    }
  }
}
