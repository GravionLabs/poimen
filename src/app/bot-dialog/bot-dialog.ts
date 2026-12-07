import { ChangeDetectionStrategy, Component, computed, inject, signal } from "@angular/core";
import { toSignal } from "@angular/core/rxjs-interop";
import { FormControl, FormGroup, ReactiveFormsModule } from "@angular/forms";
import { HxButton, HxField, HxForm, HxInput, HxInputGroup, HxMessage } from "@gravionlabs/helix-ui";
import { Validators } from "@gravionlabs/helix-ui/validators";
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

/** The refusal of `bots_create`; `field` names the control it is about, if one is. */
interface Refusal {
  field: "name" | "parent" | "identity" | "cron" | "timezone" | null;
  message: string;
}

const isRefusal = (err: unknown): err is Refusal =>
  typeof err === "object" && err !== null && "message" in err;

/** The script name rule, around the blanks that are trimmed off. */
const NAME = /^\s*[a-z0-9][a-z0-9-]{0,63}\s*$/;
const NAME_RULE =
  "Use lowercase letters, digits and -, not starting with -, at most 64 characters.";
const NAME_MISSING = "Enter a name.";

/** A field that must hold more than blanks. */
const filled = (value: string, message: string) =>
  new FormControl(value, {
    nonNullable: true,
    validators: [Validators.required(message), Validators.pattern(message, /\S/)],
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
    name: new FormControl("", {
      nonNullable: true,
      validators: [
        Validators.required(NAME_MISSING),
        Validators.pattern((value) => (value.trim() ? NAME_RULE : NAME_MISSING), NAME),
      ],
    }),
    parent: filled("", "Choose a parent directory."),
    cron: filled("0 9 * * *", "Enter a schedule."),
    timezone: filled(Intl.DateTimeFormat().resolvedOptions().timeZone, "Enter a time zone."),
    identity: filled("", "Describe the bot."),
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

  /** The error text of a control: the message of its failed rule, or the refusal about it. */
  protected errorOf(field: NonNullable<Refusal["field"]>): string | undefined {
    return Object.values<string>(this.form.controls[field].errors ?? {})[0];
  }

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
    // Drops the refusals of the last try: another field may have answered them.
    Object.values(this.form.controls).forEach((control) => control.updateValueAndValidity());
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
      made = await this.bridge.invoke<BotHome>("bots_create", {
        bot: { ...bot, name },
      });
    } catch (err) {
      this.refuse(err);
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

  /** A refusal about one field is an error of its control, any other one a message of the form. */
  private refuse(err: unknown): void {
    if (!isRefusal(err)) this.error.set(String(err));
    else if (err.field) this.form.controls[err.field].setErrors({ refused: err.message });
    else this.error.set(err.message);
  }
}
