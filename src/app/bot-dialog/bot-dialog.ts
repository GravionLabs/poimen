import { ChangeDetectionStrategy, Component, computed, inject, signal } from "@angular/core";
import { HxButton, HxField, HxInput, HxInputGroup, HxMessage } from "@gravionlabs/helix-ui";
import { ScriptRuns } from "../core/script-runs";
import { SpaceActions } from "../core/space-actions";
import { TauriBridge } from "../core/tauri";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { BotDialogState } from "./bot-dialog-state";
import { expandHome, joinPath } from "./bot-path";

/** The answer of `bots_create`. */
interface BotHome {
  dir: string;
  /** The file name of its script. */
  file: string;
}

/**
 * "New bot…" (#1841, ADR 0036): asks for a name, a parent directory, a schedule and an identity and
 * shows the directory it will create. After that the bot home opens as a space and the trust dialog
 * of its script decides whether it runs: nothing is trusted or registered here.
 */
@Component({
  selector: "app-bot-dialog",
  imports: [DialogShell, HxButton, HxField, HxInput, HxInputGroup, HxMessage],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./bot-dialog.html",
})
export class BotDialog {
  private readonly bridge = inject(TauriBridge);
  private readonly spaces = inject(SpaceActions);
  private readonly scripts = inject(ScriptRuns);
  private readonly state = inject(BotDialogState);

  private readonly home = signal("");
  protected readonly name = signal("");
  protected readonly parent = signal("");
  protected readonly cron = signal("0 9 * * *");
  protected readonly timezone = signal(Intl.DateTimeFormat().resolvedOptions().timeZone);
  protected readonly identity = signal("");
  protected readonly error = signal<string | null>(null);
  protected readonly busy = signal(false);

  private readonly parentDir = computed(() => expandHome(this.parent(), this.home()));
  /** What will be created; `null` while the name or the parent is missing. */
  protected readonly target = computed(() => {
    const name = this.name().trim();
    return name && this.parentDir() ? joinPath(this.parentDir(), name) : null;
  });
  protected readonly complete = computed(
    () =>
      this.target() !== null &&
      [this.cron(), this.timezone(), this.identity()].every((v) => v.trim() !== ""),
  );

  constructor() {
    void this.defaultParent();
  }

  private async defaultParent(): Promise<void> {
    try {
      const home = await this.bridge.invoke<string>("bots_home_dir");
      this.home.set(home);
      if (!this.parent()) this.parent.set(joinPath(home, "poimen-bots"));
    } catch (err) {
      this.error.set(String(err));
    }
  }

  protected value(event: Event): string {
    return (event.target as HTMLInputElement | HTMLTextAreaElement).value;
  }

  protected async browse(): Promise<void> {
    const dir = await this.spaces.pick();
    if (dir) this.parent.set(dir);
  }

  protected cancel(): void {
    if (!this.busy()) this.state.close();
  }

  protected async create(): Promise<void> {
    if (this.busy() || !this.complete()) return;
    this.busy.set(true);
    this.error.set(null);
    const name = this.name().trim();
    let made: BotHome;
    try {
      made = await this.bridge.invoke<BotHome>("bots_create", {
        bot: {
          parent: this.parentDir(),
          name,
          identity: this.identity(),
          cron: this.cron(),
          timezone: this.timezone(),
        },
      });
    } catch (err) {
      this.error.set(String(err));
      this.busy.set(false);
      return;
    }
    this.state.close();
    const consent = () => this.scripts.askSchedule({ name, fileName: made.file }, made.dir);
    const outcome = await this.spaces.create(made.dir, name, null, null, consent);
    // A pending project trust runs `consent` once it is answered.
    if (!outcome && !this.spaces.trust()) {
      this.spaces.fail(
        `Bot: ${name} was created in ${made.dir}, but its space did not open: ${this.spaces.error()}`,
      );
      await consent();
    }
  }
}
