import {
  ChangeDetectionStrategy,
  Component,
  EventEmitter,
  Input,
  OnInit,
  Output,
  computed,
  inject,
  signal,
} from "@angular/core";
import { HxButton, HxMessage } from "@gravionlabs/helix-ui";
import { SandboxSetup, THIS_COMPUTER } from "../core/sandbox-setup";

/**
 * The sandbox line of this computer or of one machine: whether `srt` is set up and its version
 * (ADR 0044), with "Set up sandbox" when it is missing and "Update sandbox" when it has another
 * version. Used by Settings > Sandbox > Setup only; `compact` is the `srt` step of this computer,
 * whose row says the state itself and reads it.
 */
@Component({
  selector: "app-sandbox-status",
  imports: [HxButton, HxMessage],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./sandbox-status.html",
  styles: `
    :host {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: var(--h-space-1) var(--h-space-2);
    }
    .detail {
      opacity: 0.7;
      overflow-wrap: anywhere;
    }
    .sandbox-error {
      flex-basis: 100%;
    }
  `,
})
export class SandboxStatusLine implements OnInit {
  private readonly sandbox = inject(SandboxSetup);
  protected readonly name = signal(THIS_COMPUTER);
  /** The machine; empty for this computer. */
  @Input() set machine(value: string) {
    this.name.set(value);
  }
  @Input() compact = false;
  /** This computer was set up, or the setup failed. */
  @Output() readonly changed = new EventEmitter<void>();
  protected readonly entry = computed(() => this.sandbox.entries()[this.name()]);
  protected readonly label = computed(() => this.name() || "this computer");

  ngOnInit(): void {
    if (!this.compact) void this.sandbox.check(this.name());
  }

  protected setUp(): void {
    if (this.name()) void this.sandbox.open(this.name());
    else void this.sandbox.setupHere().then(() => this.changed.emit());
  }

  protected retry(): void {
    void this.sandbox.check(this.name());
  }
}
