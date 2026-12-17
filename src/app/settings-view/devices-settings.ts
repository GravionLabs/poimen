import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  computed,
  effect,
  inject,
  signal,
  untracked,
} from "@angular/core";
import { HxButton, HxField, HxInput, HxMessage, HxSwitch } from "@gravionlabs/helix-ui";
import {
  Devices,
  countdown,
  errorText,
  groupedCode,
  qrDrawing,
  secondsLeft,
  type PairedDevice,
} from "../core/devices";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { LoadingRows } from "../ui/loading/loading-rows";

/** A change of the approval switch that waits for the user's confirmation. */
interface ApprovalChange {
  device: PairedDevice;
  on: boolean;
}

const DATE = new Intl.DateTimeFormat(undefined, {
  dateStyle: "medium",
  timeStyle: "short",
});

/**
 * Settings page "Phones" (ADR 0037): the relay, pairing a phone over a QR code with its check code,
 * and the paired phones with Revoke and the approval switch. Everything runs on the local server.
 */
@Component({
  selector: "app-devices-settings",
  imports: [DialogShell, HxButton, HxField, HxInput, HxMessage, HxSwitch, LoadingRows],
  templateUrl: "./devices-settings.html",
  styleUrls: ["./editor-base.css", "./devices-settings.css"],
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class DevicesSettings {
  protected readonly store = inject(Devices);
  protected readonly groupedCode = groupedCode;

  /** The clock of the countdown; it ticks only while an offer waits. */
  private readonly now = signal(Date.now());
  protected readonly starting = signal(false);
  protected readonly answering = signal(false);
  protected readonly relayError = signal<string | null>(null);
  protected readonly pairError = signal<string | null>(null);
  protected readonly paired = signal<string | null>(null);
  protected readonly revoking = signal<PairedDevice | null>(null);
  protected readonly revokeError = signal<string | null>(null);
  protected readonly approvalChange = signal<ApprovalChange | null>(null);
  protected readonly approvalError = signal<string | null>(null);
  protected readonly busy = signal(false);

  protected readonly qr = computed(() => {
    const offer = this.store.offer();
    return offer ? qrDrawing(offer.uri) : null;
  });
  protected readonly secondsLeft = computed(() => {
    const offer = this.store.offer();
    return offer ? secondsLeft(offer.expiresAt, this.now()) : 0;
  });
  protected readonly countdown = computed(() => countdown(this.secondsLeft()));
  /**
   * What the polite live region says: the arrival of the check code and the expiry, never the
   * countdown, and never the offer's URI.
   */
  protected readonly announcement = computed(() => {
    const request = this.store.request();
    if (request) {
      return `${request.name} wants to pair. Check code ${groupedCode(request.checkCode)}.`;
    }
    return this.store.expired() ? "The code expired before a phone used it." : "";
  });

  constructor() {
    void this.store.load();
    let timer: ReturnType<typeof setInterval> | null = null;
    const stop = () => {
      if (timer !== null) clearInterval(timer);
      timer = null;
    };
    effect(() => {
      const waiting = this.store.offer() !== null && this.store.request() === null;
      if (waiting && timer === null) {
        this.now.set(Date.now());
        timer = setInterval(() => this.now.set(Date.now()), 1000);
      } else if (!waiting) {
        stop();
      }
    });
    // An offer whose time ran out is dropped with its URI; the page shows that it expired.
    effect(() => {
      if (this.store.offer() !== null && this.secondsLeft() === 0) {
        untracked(() => this.store.expireOffer());
      }
    });
    // Leaving the page forgets the offer: the QR code is not drawn again on return.
    inject(DestroyRef).onDestroy(() => {
      stop();
      this.store.cancelPairing();
    });
  }

  protected date(ms: number | null): string {
    return ms ? DATE.format(new Date(ms)) : "Never";
  }

  protected async saveRelay(event: Event): Promise<void> {
    const input = event.target as HTMLInputElement;
    this.relayError.set(null);
    try {
      await this.store.setRelayUrl(input.value);
      input.value = this.store.relayUrl() ?? "";
    } catch (e) {
      this.relayError.set(errorText(e));
    }
  }

  protected async pair(): Promise<void> {
    this.starting.set(true);
    this.pairError.set(null);
    this.paired.set(null);
    try {
      await this.store.startPairing();
    } catch (e) {
      this.pairError.set(errorText(e));
    } finally {
      this.starting.set(false);
    }
  }

  protected async answer(accept: boolean): Promise<void> {
    const name = this.store.request()?.name ?? "";
    this.answering.set(true);
    this.pairError.set(null);
    try {
      const device = await this.store.confirm(accept);
      if (device) this.paired.set(`${name} is paired.`);
    } catch (e) {
      this.pairError.set(`${name || "The phone"} is not paired: ${errorText(e)}`);
    } finally {
      this.answering.set(false);
    }
  }

  protected askRevoke(device: PairedDevice): void {
    this.revokeError.set(null);
    this.revoking.set(device);
  }

  protected async confirmRevoke(device: PairedDevice): Promise<void> {
    this.busy.set(true);
    this.revokeError.set(null);
    try {
      await this.store.revoke(device.id);
      this.revoking.set(null);
    } catch (e) {
      this.revokeError.set(errorText(e));
    } finally {
      this.busy.set(false);
    }
  }

  /** The switch does not move by itself: the change waits for the confirmation. */
  protected askApprovals(device: PairedDevice, event: Event): void {
    event.preventDefault();
    this.approvalError.set(null);
    this.approvalChange.set({ device, on: !device.allowApprovals });
  }

  protected async confirmApprovals(change: ApprovalChange): Promise<void> {
    this.busy.set(true);
    this.approvalError.set(null);
    try {
      await this.store.setApprovals(change.device.id, change.on);
      this.approvalChange.set(null);
    } catch (e) {
      this.approvalError.set(errorText(e));
    } finally {
      this.busy.set(false);
    }
  }
}
