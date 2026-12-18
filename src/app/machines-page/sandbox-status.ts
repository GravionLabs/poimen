import {
  ChangeDetectionStrategy,
  Component,
  Input,
  OnInit,
  computed,
  inject,
  signal,
} from "@angular/core";
import { HxButton, HxMessage } from "@gravionlabs/helix-ui";
import { SandboxSetup, THIS_COMPUTER } from "../core/sandbox-setup";

/**
 * The sandbox line of this computer or of one machine: whether `srt` is set up and its version
 * (ADR 0044). With `actions`, "Set up sandbox" when it is missing and "Update sandbox" when it has
 * another version.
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
  private readonly offersSetup = signal(true);
  /** `false`: the state alone (the Machines page). */
  @Input() set actions(value: boolean) {
    this.offersSetup.set(value);
  }
  protected readonly canSetUp = this.offersSetup.asReadonly();
  protected readonly entry = computed(() => this.sandbox.entries()[this.name()]);
  protected readonly label = computed(() => this.name() || "this computer");

  ngOnInit(): void {
    void this.sandbox.check(this.name());
  }

  protected setUp(): void {
    if (this.name()) void this.sandbox.open(this.name());
    else void this.sandbox.setupHere();
  }

  protected retry(): void {
    void this.sandbox.check(this.name());
  }
}
