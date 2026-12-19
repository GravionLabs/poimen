import {
  ChangeDetectionStrategy,
  Component,
  OnInit,
  computed,
  inject,
  signal,
} from "@angular/core";
import { HxButton, HxMessage, HxTag } from "@gravionlabs/helix-ui";
import { Machines } from "../core/machines";
import { SandboxSetup, THIS_COMPUTER } from "../core/sandbox-setup";
import { TauriBridge } from "../core/tauri";
import { SANDBOX_GUIDE, SANDBOX_WSL_GUIDE } from "../deliver/sandbox-guide";
import { SandboxStatusLine } from "../machines-page/sandbox-status";
import { SandboxSetupDialog } from "./sandbox-setup-dialog";

/** One check of `poimen doctor` (`sandbox_checks.rs`). */
export interface SandboxCheck {
  id: string;
  ok: boolean;
  detail: string;
  fix?: string | null;
}

/**
 * Settings > Sandbox > Setup (ADR 0044, experimental): `srt` of this computer and of each machine
 * with its setup, and the sandbox checks of `poimen doctor` for this computer.
 */
@Component({
  selector: "app-sandbox-setup-page",
  imports: [HxButton, HxMessage, HxTag, SandboxSetupDialog, SandboxStatusLine],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./sandbox-setup-page.html",
  styleUrls: ["./editor-base.css", "./sandbox-page.css"],
})
export class SandboxSetupPage implements OnInit {
  private readonly bridge = inject(TauriBridge);
  private readonly setup = inject(SandboxSetup);
  protected readonly machines = inject(Machines);

  protected readonly checks = signal<SandboxCheck[]>([]);
  private readonly here = computed(() => this.setup.entries()[THIS_COMPUTER]);
  protected readonly unavailable = computed(() => this.here()?.status?.state === "unsupported");

  ngOnInit(): void {
    void this.machines.refresh();
    void this.readChecks();
  }

  private async readChecks(): Promise<void> {
    try {
      const checks = await this.bridge.invoke<SandboxCheck[]>("sandbox_checks");
      this.checks.set(Array.isArray(checks) ? checks : []);
    } catch {
      this.checks.set([]);
    }
  }

  protected openGuide(): void {
    void this.bridge.openUrl(SANDBOX_GUIDE);
  }

  protected openWslGuide(): void {
    void this.bridge.openUrl(SANDBOX_WSL_GUIDE);
  }
}
