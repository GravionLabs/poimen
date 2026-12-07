import { ChangeDetectionStrategy, Component, computed, inject, signal } from "@angular/core";
import { toSignal } from "@angular/core/rxjs-interop";
import { FormControl, FormGroup, ReactiveFormsModule, Validators } from "@angular/forms";
import { HxButton, HxField, HxForm, HxInput, HxInputGroup, HxMessage } from "@gravionlabs/helix-ui";
import { ScriptRuns } from "../core/script-runs";
import { SpaceActions } from "../core/space-actions";
import { TauriBridge } from "../core/tauri";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { BotDialogState } from "./bot-dialog-state";
import { joinPath } from "./bot-path";

/** The answer of `bots_create`. */
interface BotHome {
  dir: string;
  /** The file name of its script. */
  file: string;
}

/** A field that must hold more than blanks. */
const filled = (value: string) =>
  new FormControl(value, {
    nonNullable: true,
    validators: [Validators.required, Validators.pattern(/\S/)],
  });

/**
 * "New bot…" (#1841, ADR 0036): asks for a name, a parent directory, a schedule and an identity and
 * shows the directory it will create. After that the bot home opens as a space and the trust dialog
 * of its script decides whether it runs: nothing is trusted or registered here.
 */
@Component({
  selector: "app-bot-dialog",
  imports: [
    DialogShell,
    HxButton,
    HxField,
    HxForm,
    HxInput,
    HxInputGroup,
    HxMessage,
    ReactiveFormsModule,
  ],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./bot-dialog.html",
})
export class BotDialog {
  private readonly bridge = inject(TauriBridge);
  private readonly spaces = inject(SpaceActions);
  private readonly scripts = inject(ScriptRuns);
  private readonly state = inject(BotDialogState);

  protected readonly form = new FormGroup({
    name: filled(""),
    parent: filled(""),
    cron: filled("0 9 * * *"),
    timezone: filled(Intl.DateTimeFormat().resolvedOptions().timeZone),
    identity: filled(""),
  });
  protected readonly error = signal<string | null>(null);
  protected readonly busy = signal(false);

  private readonly values = toSignal(this.form.valueChanges, {
    initialValue: this.form.getRawValue(),
  });
  /** What will be created; `null` while the name or the parent is missing. */
  protected readonly target = computed(() => {
    const { name = "", parent = "" } = this.values();
    return name.trim() && parent ? joinPath(parent, name.trim()) : null;
  });

  constructor() {
    void this.defaultParent();
  }

  private async defaultParent(): Promise<void> {
    try {
      const home = await this.bridge.invoke<string>("bots_home_dir");
      const { parent } = this.form.controls;
      if (!parent.value) parent.setValue(joinPath(home, "poimen-bots"));
    } catch (err) {
      this.error.set(String(err));
    }
  }

  protected async browse(): Promise<void> {
    const dir = await this.spaces.pick();
    if (dir) this.form.controls.parent.setValue(dir);
  }

  protected cancel(): void {
    if (!this.busy()) this.state.close();
  }

  protected async create(): Promise<void> {
    if (this.busy()) return;
    if (this.form.invalid) {
      this.form.markAllAsTouched();
      return;
    }
    this.busy.set(true);
    this.error.set(null);
    const bot = this.form.getRawValue();
    const name = bot.name.trim();
    let made: BotHome;
    try {
      made = await this.bridge.invoke<BotHome>("bots_create", { bot: { ...bot, name } });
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
