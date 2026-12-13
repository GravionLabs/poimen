import {
  ChangeDetectionStrategy,
  Component,
  computed,
  inject,
  linkedSignal,
  output,
  signal,
} from "@angular/core";
import { type Terminal } from "../core/snapshot";
import { HOOK_AGENT_KINDS, startableKinds, statusNote } from "../core/backend";
import { TauriBridge } from "../core/tauri";
import { parseHarnesses, SettingsStore, type HarnessInfo } from "../core/settings";
import { accountChoice, accountOptions } from "../core/accounts";
import { PaneActions, type PaneClosed } from "../core/pane-actions";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { Icon } from "../ui/icon/icon";
import { NgTemplateOutlet } from "@angular/common";
import { HxButton, HxField, HxSelect, HxInput, HxMessage, HxRadio } from "@gravionlabs/helix-ui";

/** The question for a new pane (its type) or a pane close (confirmation), and action errors. */
@Component({
  selector: "app-pane-dialog",
  imports: [
    DialogShell,
    HxButton,
    Icon,
    HxField,
    HxSelect,
    HxInput,
    HxMessage,
    HxRadio,
    NgTemplateOutlet,
  ],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./pane-dialog.html",
  styleUrl: "./pane-dialog.css",
})
export class PaneDialog {
  protected readonly actions = inject(PaneActions);
  /** A terminal was created; the host opens it. */
  readonly created = output<Terminal>();
  /** A pane was closed; the host drops its tab or hands it to the successor. */
  readonly closed = output<PaneClosed>();
  /** Only the kinds that can report (#410). */
  private readonly bridge = inject(TauriBridge);
  private readonly harnesses = signal<HarnessInfo[]>([]);
  protected readonly kinds = computed(() => startableKinds(this.harnesses().map((h) => h.id)));
  protected readonly note = (kind: string) => statusNote(kind);
  protected readonly kindOptions = computed(() =>
    this.kinds().map((kind) => ({ label: `${kind}${this.note(kind)}`, value: kind })),
  );
  /** The kind picked in the agent dialog; every dialog starts without one. */
  protected readonly chosenKind = linkedSignal<unknown, string | null>({
    source: () => this.actions.dialog(),
    computation: () => null,
  });
  /** The kind that starts: the picked one, else the first of the list. */
  protected readonly kind = computed(() => this.chosenKind() ?? this.kinds()[0] ?? "");
  /** The types of a new pane besides Terminal: the installed harnesses (#1049). */
  protected readonly agents = computed(() => this.harnesses().filter((h) => h.available));
  private readonly settings = inject(SettingsStore);
  /** The type picked in the new pane dialog; every dialog starts with Terminal. */
  protected readonly chosenType = linkedSignal<unknown, string>({
    source: () => this.actions.dialog(),
    computation: () => "terminal",
  });
  /** The agent the account select is for: the kind of the agent dialog, the type of a new pane. */
  private readonly accountAgent = computed(() =>
    this.actions.dialog()?.kind === "new" ? this.chosenType() : this.kind(),
  );
  /** The accounts of that agent (ADR 0031, #1351); empty: no select. */
  protected readonly accountOptions = computed(() =>
    accountOptions(this.settings.settings().accounts, this.accountAgent()),
  );
  /** The picked account name; `""` is the default directory. Reset with the agent. */
  protected readonly chosenAccount = linkedSignal<unknown, string>({
    source: () => [this.actions.dialog(), this.accountAgent()],
    computation: () => "",
  });

  constructor() {
    this.bridge
      .invoke<unknown>("get_harnesses")
      .then((raw) => this.harnesses.set(parseHarnesses(raw)))
      .catch(() => this.harnesses.set([]));
  }

  /** What a type starts: its program and the status note (#1185). */
  protected detail(agent: HarnessInfo): string {
    const program = agent.command.length > 0 ? agent.command.join(" ") : agent.id;
    return `${program}${this.note(agent.id)}`;
  }

  /** The `account` argument of the start, `null` for the default directory. */
  private account() {
    return this.accountOptions().length > 0
      ? accountChoice(this.accountAgent(), this.chosenAccount())
      : null;
  }

  /** A double click on a type creates the pane. */
  protected submit(event: Event): void {
    (event.currentTarget as HTMLElement).querySelector("input")?.form?.requestSubmit();
  }

  protected async create(form: HTMLFormElement): Promise<void> {
    const typed = new FormData(form).get("type");
    const type = typeof typed === "string" ? typed : "terminal";
    const harness = type === "terminal" ? undefined : this.agents().find((h) => h.id === type);
    // A harness without hooks runs its own program and arguments, not its id as the program.
    const [program = type, ...base] = harness?.command ?? [];
    const agent = !harness
      ? undefined
      : HOOK_AGENT_KINDS.includes(type) || harness.command.length === 0
        ? { kind: type, args: [] }
        : { kind: program, args: base };
    const pane = await this.actions.confirmNew(agent, agent ? this.account() : null);
    if (pane) this.created.emit(pane);
  }

  protected async close(): Promise<void> {
    const closed = await this.actions.confirmClose();
    if (closed) this.closed.emit(closed);
  }

  protected async restart(): Promise<void> {
    const closed = await this.actions.confirmRestart();
    if (closed) this.closed.emit(closed);
  }

  protected async startAgent(form: HTMLFormElement): Promise<void> {
    const data = new FormData(form);
    const field = (key: string): string => {
      const value = data.get(key);
      return typeof value === "string" ? value : "";
    };
    const kind = this.kind();
    const args = field("args");
    // A harness without hooks runs its own program and arguments, not its id as the program.
    const harness = this.harnesses().find((h) => h.id === kind);
    if (harness && harness.command.length > 0 && !HOOK_AGENT_KINDS.includes(kind)) {
      const [program = kind, ...base] = harness.command;
      const line = [...base, args].join(" ");
      await this.actions.confirmStartAgent(program, field("name"), line, this.account());
      return;
    }
    await this.actions.confirmStartAgent(kind, field("name"), args, this.account());
  }

  protected async saveLayout(form: HTMLFormElement): Promise<void> {
    const name = new FormData(form).get("name");
    await this.actions.confirmSaveLayout(typeof name === "string" ? name : "");
  }

  protected cancel(): void {
    this.actions.cancel();
  }
}
