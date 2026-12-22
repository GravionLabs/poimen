import {
  ChangeDetectionStrategy,
  Component,
  computed,
  effect,
  inject,
  signal,
  untracked,
} from "@angular/core";
import { HxButton, HxField, HxInput, HxMessage, HxSelect, HxSwitch } from "@gravionlabs/helix-ui";
import { SettingsStore } from "../core/settings";
import { TauriBridge } from "../core/tauri";
import {
  AgentActions,
  milestoneTarget,
  promptRequest,
  type PromptStart,
} from "../github/agent-actions";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { DeliverLauncher } from "./deliver-launcher";
import { Deliver } from "./deliver";
import { DeliverPromptMemory, EMPTY_PROMPT, type PromptValues } from "./deliver-prompt-memory";
import {
  activeText,
  missingText,
  requestOf,
  targetError,
  targetText,
  type DeliverPlan,
  type DeliverRequest,
  type DeliverTarget,
} from "./deliver-start";
import { selectOptions } from "../ui/select/select-options";

/** The option of "Start with" that starts one agent with the user's prompt. */
const PROMPT = "prompt";
/** The option of a runner; the prefix keeps a runner named "prompt" apart. */
const runnerOption = (name: string) => `runner:${name}`;

/**
 * The dialog that shows before a runner starts (#746): the runners of the settings that take the
 * target, "Keep watching" for one that can, the base branch and the exact command line it types.
 * With a loop already running for the repository it says so and offers no second one. "Agent with
 * prompt" starts one agent for the whole target through the agent actions; without a runner for
 * the target it is all the dialog offers.
 */
@Component({
  selector: "app-deliver-dialog",
  imports: [DialogShell, HxButton, HxField, HxSelect, HxInput, HxMessage, HxSwitch],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./deliver-dialog.html",
  styleUrl: "./deliver-dialog.css",
})
export class DeliverDialog {
  protected readonly launcher = inject(DeliverLauncher);
  private readonly deliver = inject(Deliver);
  private readonly actions = inject(AgentActions);
  private readonly bridge = inject(TauriBridge);
  private readonly memory = inject(DeliverPromptMemory);
  private readonly settings = inject(SettingsStore);
  protected readonly milestoneOptions = computed(() =>
    selectOptions(this.launcher.opened()?.milestones ?? []),
  );
  protected readonly targetText = targetText;

  protected readonly milestone = signal<string | null>(null);
  protected readonly watch = signal(false);
  protected readonly plan = signal<DeliverPlan | null>(null);
  /** The request `plan` was asked for: a start sends only the request whose command is shown. */
  private readonly planned = signal<DeliverRequest | null>(null);
  private seq = 0;

  /** The runners that take the kind of target the dialog is open for. */
  protected readonly runners = computed(() => {
    const kind = this.launcher.opened()?.target.kind;
    return this.settings.settings().runners.filter((r) => kind && r.targets.includes(kind));
  });
  protected readonly ways = computed(() => [
    ...this.runners().map((r) => ({ label: r.name, value: runnerOption(r.name) })),
    { label: "Agent with prompt", value: PROMPT },
  ]);
  protected readonly places = [
    { label: "Repository root", value: "root" },
    { label: "Worktree", value: "worktree" },
  ];
  private readonly chosenWay = signal<string | null>(null);
  /** The chosen option of "Start with": the first one until the user picks, or when it is gone. */
  protected readonly way = computed(() => {
    const values = this.ways().map((w) => w.value);
    return values.find((v) => v === this.chosenWay()) ?? values[0]!;
  });
  /** The chosen runner; `undefined` for "Agent with prompt". */
  protected readonly runner = computed(() =>
    this.runners().find((r) => runnerOption(r.name) === this.way()),
  );
  protected readonly canWatch = computed(() => (this.runner()?.watchArgs.length ?? 0) > 0);
  protected readonly values = signal<PromptValues>(EMPTY_PROMPT);
  protected readonly promptError = signal<string | null>(null);
  /** The values the backend has checked. */
  private readonly checkedStart = signal<PromptStart | null>(null);
  private promptSeq = 0;

  /** The target with the milestone the picker has chosen. */
  protected readonly target = computed<DeliverTarget | null>(() => {
    const open = this.launcher.opened();
    if (!open) return null;
    const picked = this.milestone();
    return open.target.kind === "milestone" && picked
      ? { kind: "milestone", name: picked }
      : open.target;
  });

  protected readonly request = computed(() => {
    const target = this.target();
    const runner = this.runner()?.name ?? null;
    return target ? requestOf(target, { runner, watch: this.canWatch() && this.watch() }) : null;
  });

  /** What to do about the missing program of the chosen runner, else `null`. */
  protected readonly missing = computed(() => {
    const runner = this.runner();
    const known = this.planned() === this.request() && this.plan()?.available === false;
    return runner && known ? missingText(runner) : null;
  });

  /** The refusal of a second start, else `null`. */
  protected readonly refusal = computed(() => {
    const open = this.launcher.opened();
    const active = open ? this.deliver.activeLoop(open.root) : undefined;
    return active ? activeText(active) : null;
  });

  /** Why the values cannot start, else `null`. */
  protected readonly invalid = computed(() => {
    const target = this.target();
    return target ? targetError(target) : null;
  });

  protected readonly canStart = computed(
    () =>
      this.runner() !== undefined &&
      this.request() !== null &&
      this.planned() === this.request() &&
      this.plan()?.available === true &&
      this.plan()?.error === null &&
      this.refusal() === null,
  );

  /** What "Start agent" would start; `null` until the plan has told the base and with no prompt. */
  protected readonly promptStart = computed<PromptStart | null>(() => {
    const open = this.launcher.opened();
    const target = this.target();
    const plan = this.plan();
    const values = this.values();
    if (!open || !target || !plan || this.runner() || !values.prompt.trim()) return null;
    const targets =
      target.kind === "milestone"
        ? [milestoneTarget(open.repo, open.root, target.name)]
        : open.issues;
    return { ...values, targets, base: plan.base ?? "" };
  });

  protected readonly canStartAgent = computed(
    () =>
      this.promptStart() !== null &&
      this.checkedStart() === this.promptStart() &&
      this.promptError() === null &&
      this.invalid() === null,
  );

  private readonly presetActions = computed(() => {
    const open = this.launcher.opened();
    const target = this.target();
    if (!open || !target) return [];
    return this.actions.presets(
      target.kind === "milestone"
        ? [milestoneTarget(open.repo, open.root, target.name)]
        : open.issues,
    );
  });
  protected readonly presetOptions = computed(() =>
    this.presetActions().map((a) => ({ label: a.label, value: a.id })),
  );

  protected readonly placeholderHint = computed(() => {
    const own = this.target()?.kind === "milestone" ? "{milestone}" : "{nrs}";
    return `Placeholders: ${own}, {repo}, {base}`;
  });

  protected readonly harnessOptions = computed(() => [
    { label: "(default harness)", value: "" },
    ...selectOptions(this.actions.harnesses().map((h) => h.id)),
  ]);
  /** The models of the chosen harness (the default one is the first of the registry). */
  protected readonly modelOptions = computed(() => {
    const { harness, model } = this.values();
    const all = this.actions.harnesses();
    const known = (harness ? all.find((h) => h.id === harness) : all[0])?.models ?? [];
    const models = model && !known.includes(model) ? [model, ...known] : known;
    return [{ label: "(harness default)", value: "" }, ...selectOptions(models)];
  });

  constructor() {
    // A new dialog starts from its own target, without watching.
    effect(() => {
      const open = this.launcher.opened();
      untracked(() => {
        this.milestone.set(open?.target.kind === "milestone" ? open.target.name : null);
        this.watch.set(false);
        this.plan.set(null);
        this.planned.set(null);
        this.chosenWay.set(null);
        this.values.set(open ? this.memory.load(open.root) : EMPTY_PROMPT);
        this.promptError.set(null);
        this.checkedStart.set(null);
        if (open) {
          void this.actions.load(open.root);
          void this.actions.loadHarnesses();
        }
      });
    });
    // The backend checks the prompt as it changes, so a refusal shows before the start.
    effect(() => {
      const start = this.promptStart();
      const seq = ++this.promptSeq;
      if (!start) {
        untracked(() => this.promptError.set(null));
        return;
      }
      void this.bridge
        .invoke("agent_prompt_plan", { start: promptRequest(start) })
        .then(() => null)
        .catch((err: unknown) =>
          err && typeof err === "object" && "message" in err ? String(err.message) : String(err),
        )
        .then((error) => {
          if (seq !== this.promptSeq) return;
          this.promptError.set(error);
          this.checkedStart.set(start);
        });
    });
    // The plan (command line, base, whether the command exists) follows the values.
    effect(() => {
      const open = this.launcher.opened();
      const request = this.request();
      const target = this.target();
      const runner = this.runner()?.name ?? null;
      if (!open || !target) return;
      const seq = ++this.seq;
      // An invalid value still asks, to learn whether the command exists.
      const asked = request ?? { runner, target };
      void this.launcher
        .plan(open.root, asked)
        .then((plan) => {
          if (seq !== this.seq) return;
          this.plan.set(plan);
          this.planned.set(request);
        })
        .catch(() => seq === this.seq && this.plan.set(null));
    });
  }

  protected checked(event: Event): boolean {
    return (event.target as HTMLInputElement).checked;
  }

  protected start(): void {
    const open = this.launcher.opened();
    const request = this.request();
    if (open && request && this.canStart()) void this.launcher.start(open.root, request);
  }

  protected setWay(way: string | null): void {
    this.chosenWay.set(way);
  }

  protected patch(patch: Partial<PromptValues>): void {
    this.values.update((v) => ({ ...v, ...patch }));
  }

  protected typed(event: Event): void {
    this.patch({ prompt: (event.target as HTMLTextAreaElement).value });
  }

  protected setWhere(where: string | null): void {
    this.patch({ where: where === "worktree" ? "worktree" : "root" });
  }

  /** A preset fills the prompt; the other values stay the user's. */
  protected usePreset(id: string | null): void {
    const action = this.presetActions().find((a) => a.id === id);
    if (action) this.patch({ prompt: action.prompt });
  }

  protected startAgent(): void {
    const open = this.launcher.opened();
    const start = this.promptStart();
    if (!open || !start || !this.canStartAgent()) return;
    this.memory.save(open.root, this.values());
    this.launcher.close();
    void this.actions.startPrompt(start);
  }

  protected showRun(): void {
    const open = this.launcher.opened();
    if (open) this.launcher.showRun(open.root);
  }
}
