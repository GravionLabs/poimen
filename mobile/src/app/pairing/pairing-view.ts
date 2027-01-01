import {
  ChangeDetectionStrategy,
  Component,
  computed,
  EventEmitter,
  inject,
  Output,
  signal,
} from "@angular/core";
import { HxMobileShell } from "@gravionlabs/helix-app/workbench";
import { HxButton, HxField, HxInput, HxMessage, HxProgressSpinner } from "@gravionlabs/helix-ui";
import { Bridge, PairStarted } from "../bridge";
import { clock, secondsLeft } from "../clock";

/** Where a pairing stands. */
type Step =
  | { kind: "input" }
  | { kind: "connecting" }
  | { kind: "waiting"; started: PairStarted }
  | { kind: "paired" }
  | { kind: "refused" };

/** The text of a rejected command or scan. */
function reason(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return String(error);
}

/**
 * Pairs this phone with a machine: the offer comes from a scanned QR code or a pasted
 * `poimen-pair:` link; then the check code is shown until the user confirms on the machine.
 */
@Component({
  selector: "app-pairing-view",
  imports: [HxButton, HxField, HxInput, HxMessage, HxMobileShell, HxProgressSpinner],
  templateUrl: "./pairing-view.html",
  styles: `
    .pairing {
      display: flex;
      flex-direction: column;
      gap: var(--h-space-4);
      padding: var(--h-space-4);
    }

    p {
      margin: 0;
    }

    .hint {
      color: var(--h-text-muted-color);
      max-inline-size: var(--h-measure-text);
    }

    input[hx-input] {
      min-height: var(--h-target-size-min);
    }

    .code {
      font-family: var(--h-font-family-mono);
      font-size: var(--h-font-size-xl);
      letter-spacing: 0.2em;
    }

    .busy {
      display: flex;
      align-items: center;
      gap: var(--h-space-2);
    }

    /* The size Helix gives the spinner of a loading table. */
    .busy hx-progress-spinner {
      flex: none;
      width: 2.5rem;
      height: 2.5rem;
    }

    .actions {
      display: flex;
      justify-content: flex-end;
      gap: var(--h-space-2);
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class PairingView {
  private readonly bridge = inject(Bridge);

  /**
   * The pairing is over: confirmed, or left with Cancel. A decorator output: the specs run
   * without the signal-input transform.
   */
  @Output() readonly closed = new EventEmitter<void>();

  protected readonly step = signal<Step>({ kind: "input" });
  protected readonly uri = signal("");
  protected readonly deviceName = signal("My phone");
  protected readonly error = signal<string | null>(null);
  /** The pairing that waits for the user on the machine. */
  protected readonly waiting = computed(() => {
    const step = this.step();
    return step.kind === "waiting" ? step.started : null;
  });
  private readonly now = clock(() => this.waiting() !== null);
  /** The time until the offer of the waiting pairing ends, as `m:ss`. */
  protected readonly timeLeft = computed(() => {
    const left = secondsLeft(this.waiting()?.expiresAt ?? 0, this.now());
    return `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`;
  });
  /** The user left with Cancel: what still arrives is ignored. */
  private cancelled = false;

  protected setUri(event: Event): void {
    this.uri.set((event.target as HTMLTextAreaElement).value);
  }

  protected setDeviceName(event: Event): void {
    this.deviceName.set((event.target as HTMLInputElement).value);
  }

  protected canPair(): boolean {
    return this.uri().trim() !== "" && this.deviceName().trim() !== "";
  }

  protected async scanCode(): Promise<void> {
    this.error.set(null);
    let scanned: string;
    try {
      scanned = await this.bridge.scanQrCode();
    } catch (error) {
      if (this.cancelled) return;
      this.error.set(`The code could not be scanned: ${reason(error)}`);
      return;
    }
    if (this.cancelled) return;
    this.uri.set(scanned);
    await this.pair();
  }

  protected async pair(): Promise<void> {
    if (!this.canPair()) return;
    this.error.set(null);
    this.step.set({ kind: "connecting" });
    const uri = this.uri().trim();
    let started: PairStarted;
    try {
      started = await this.bridge.pairStart(uri, this.deviceName().trim());
    } catch (error) {
      if (this.cancelled) return;
      this.error.set(reason(error));
      this.step.set({ kind: "input" });
      return;
    }
    if (this.cancelled) {
      // The cancel reached the core before the pairing it ends, or after its handshake.
      this.endPairing(uri);
      return;
    }
    this.step.set({ kind: "waiting", started });
    try {
      const outcome = await this.bridge.pairWait(started.offerId);
      if (this.cancelled) return;
      this.step.set({ kind: outcome === "confirmed" ? "paired" : "refused" });
    } catch (error) {
      if (this.cancelled) return;
      this.error.set(reason(error));
      this.step.set({ kind: "refused" });
    }
  }

  /** Back is Cancel, except after a confirmed pairing, where it is Done: it cancels nothing. */
  protected back(): void {
    if (this.step().kind === "paired") this.closed.emit();
    else this.cancel();
  }

  /** Leaves the view at once; a pairing under way ends in the core, so that no machine is kept. */
  protected cancel(): void {
    this.cancelled = true;
    const step = this.step().kind;
    if (step === "connecting" || step === "waiting") this.endPairing(this.uri().trim());
    this.closed.emit();
  }

  private endPairing(uri: string): void {
    // The view is gone: nobody is left to tell of a failure.
    this.bridge.pairCancel(uri).catch(() => undefined);
  }

  protected startOver(): void {
    this.uri.set("");
    this.error.set(null);
    this.step.set({ kind: "input" });
  }
}
