import { Injectable, computed, inject, signal } from "@angular/core";
import { EditorTabs } from "../core/editor-tabs";
import { SETUP_STEPS, type SetupOutcome, type SetupStep } from "../core/onboarding-state";
import { SpaceActions } from "../core/space-actions";
import { SpacesStore } from "../core/spaces-store";
import { UiState } from "../core/ui-state";

/** The space the user focused last, else the last of the list; `null` without spaces. */
export function lastSpace(
  spaces: readonly { space_id: string }[],
  focused: Readonly<Record<string, number>>,
): string | null {
  let best: string | null = spaces.at(-1)?.space_id ?? null;
  let time = -1;
  for (const { space_id } of spaces) {
    const at = focused[space_id];
    if (at !== undefined && at > time) {
      best = space_id;
      time = at;
    }
  }
  return best;
}

/**
 * The first-run setup (ADR 0022): which step is open and what is remembered about it. It opens by
 * itself on a first start and by hand at any time; only the former records its progress.
 */
@Injectable({ providedIn: "root" })
export class Onboarding {
  private readonly ui = inject(UiState);
  private readonly store = inject(SpacesStore);
  private readonly editor = inject(EditorTabs);
  private readonly spaces = inject(SpaceActions);

  private readonly _step = signal<SetupStep | null>(null);
  private readonly _openedItself = signal(false);
  private started = false;
  /** Whether the open setup is the one that opened by itself. */
  private byItself = false;

  /** The step shown; `null` while setup is closed. */
  readonly step = this._step.asReadonly();
  /** The hooks dialog stays away while setup is open and in a run in which it opened by itself. */
  readonly hidesHooksOffer = computed(() => this._openedItself() || this._step() !== null);

  /** Opens setup when this start asks for it, at the step last shown. Only the first call acts. */
  startIfDue(): void {
    if (this.started) return;
    this.started = true;
    if (!this.ui.setupDue || this._step() !== null) return;
    this.byItself = true;
    this._openedItself.set(true);
    this.go(this.ui.onboarding()?.lastStep ?? "tools");
  }

  /** "Open Setup": always from the first step; nothing is recorded until it is closed. */
  open(): void {
    if (this._step() !== null) return;
    this.byItself = false;
    this._step.set("tools");
  }

  go(step: SetupStep): void {
    this._step.set(step);
    if (this.byItself) this.ui.setOnboarding({ lastStep: step });
  }

  /** The step `delta` places away, if there is one. */
  move(delta: 1 | -1): void {
    const at = SETUP_STEPS.findIndex((s) => s.id === this._step());
    const next = at < 0 ? undefined : SETUP_STEPS[at + delta];
    if (next) this.go(next.id);
  }

  /** Closed any other way than finishing; reverts nothing. */
  dismiss(): void {
    this.close("dismissed");
  }

  /**
   * The finishing action of the last step: closes setup, then opens the "New space" dialog, or the
   * last space, or without spaces the start page.
   */
  finish(newSpace = false): void {
    if (!this.close("completed")) return;
    if (newSpace) {
      this.spaces.ask();
      return;
    }
    if (!this.store.loaded()) return;
    const space = lastSpace(this.store.all().spaces, this.ui.recentSpaces());
    // The start page shows when no tab is open; closing a view ends no terminal.
    if (space === null) this.editor.closeAll();
    else this.editor.openSpace(space);
  }

  private close(outcome: SetupOutcome): boolean {
    const step = this._step();
    if (step === null) return false;
    this.ui.setOnboarding({ lastStep: step, closedAt: new Date().toISOString(), outcome });
    this._step.set(null);
    return true;
  }
}
