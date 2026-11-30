import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  Injector,
  afterNextRender,
  computed,
  inject,
  signal,
} from "@angular/core";
import { HxButton } from "@gravionlabs/helix-ui";
import { SETUP_STEPS, type SetupStep } from "../core/onboarding-state";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { AgentStep } from "./agent-step";
import { AppearanceStep } from "./appearance-step";
import { IntegrationsStep } from "./integrations-step";
import { NotificationsStep } from "./notifications-step";
import { Onboarding } from "./onboarding";
import { SpaceStep } from "./space-step";
import { ToolsStep } from "./tools-step";

/**
 * The setup dialog: the progress (every step can be clicked), the open step and its buttons.
 * Escape, the backdrop and the close icon ask before they skip the setup; "Set up later" closes it
 * at once.
 */
@Component({
  selector: "app-onboarding-dialog",
  imports: [
    HxButton,
    DialogShell,
    ToolsStep,
    AgentStep,
    AppearanceStep,
    IntegrationsStep,
    NotificationsStep,
    SpaceStep,
  ],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./onboarding-dialog.html",
  styleUrl: "./onboarding-dialog.css",
})
export class OnboardingDialog {
  protected readonly onboarding = inject(Onboarding);
  private readonly host: ElementRef<HTMLElement> = inject(ElementRef);
  private readonly injector = inject(Injector);

  protected readonly steps = SETUP_STEPS;
  /** The question "Skip setup?" is shown instead of the step. */
  protected readonly asking = signal(false);
  protected readonly first = computed(() => this.onboarding.step() === SETUP_STEPS[0].id);
  protected readonly last = computed(() => this.onboarding.step() === SETUP_STEPS.at(-1)!.id);

  constructor() {
    this.onboarding.startIfDue();
  }

  protected go(step: SetupStep): void {
    this.onboarding.go(step);
    this.keepFocus();
  }

  protected move(delta: 1 | -1): void {
    this.onboarding.move(delta);
    this.keepFocus();
  }

  /** Enter outside a button: the primary action of the step. */
  protected confirm(): void {
    if (this.asking()) return;
    if (this.last()) this.onboarding.finish();
    else this.move(1);
  }

  /** Escape, the backdrop or the close icon: asks first; while asking it goes back. */
  protected cancel(): void {
    this.asking.update((asking) => !asking);
    this.keepFocus();
  }

  protected skip(): void {
    this.asking.set(false);
    this.onboarding.dismiss();
  }

  /** The focused button may be gone after a change of view: the focus stays in the dialog. */
  private keepFocus(): void {
    afterNextRender(
      () => {
        const dialog = this.host.nativeElement.querySelector("dialog");
        if (!dialog) return;
        const wanted = this.asking()
          ? dialog.querySelector<HTMLElement>(".keep")
          : dialog.contains(document.activeElement)
            ? null
            : dialog.querySelector<HTMLElement>(".primary");
        wanted?.focus();
      },
      { injector: this.injector },
    );
  }
}
