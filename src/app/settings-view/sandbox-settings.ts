import {
  ChangeDetectionStrategy,
  Component,
  OnInit,
  computed,
  inject,
  signal,
} from "@angular/core";
import { HxButton, HxField, HxInput, HxMessage, HxSelect, HxTag } from "@gravionlabs/helix-ui";
import { SandboxSetup, THIS_COMPUTER } from "../core/sandbox-setup";
import { SettingsStore, type SandboxProfile } from "../core/settings";
import { TauriBridge } from "../core/tauri";
import { SandboxStatusLine } from "../machines-page/sandbox-status";

export const SANDBOX_GUIDE = "https://gravionlabs.github.io/poimen/guide/sandbox";

/** One check of `poimen doctor` (`sandbox_checks.rs`). */
export interface SandboxCheck {
  id: string;
  ok: boolean;
  detail: string;
}

/**
 * The sandbox settings (ADR 0044, experimental): the default profile, the user's own hosts and the
 * sandbox checks of `poimen doctor` for this computer. Unavailable on Windows.
 */
@Component({
  selector: "app-sandbox-settings",
  imports: [HxButton, HxField, HxInput, HxMessage, HxSelect, HxTag, SandboxStatusLine],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./sandbox-settings.html",
  styles: `
    :host {
      display: flex;
      flex-direction: column;
      gap: var(--h-space-2);
    }
    ul {
      margin: 0;
      padding: 0;
      list-style: none;
    }
    .check-detail {
      opacity: 0.7;
      overflow-wrap: anywhere;
    }
    .guide {
      align-self: flex-start;
    }
  `,
})
export class SandboxSettingsSection implements OnInit {
  private readonly store = inject(SettingsStore);
  private readonly bridge = inject(TauriBridge);
  private readonly setup = inject(SandboxSetup);

  protected readonly settings = this.store.settings;
  protected readonly profiles = [
    { label: "none: as you", value: "none" },
    {
      label: "worktree: writes in the worktree, listed hosts only",
      value: "worktree",
    },
    { label: "offline: the harness API only", value: "offline" },
  ];
  protected readonly checks = signal<SandboxCheck[]>([]);
  protected readonly unavailable = computed(
    () => this.setup.entries()[THIS_COMPUTER]?.status?.state === "unsupported",
  );

  ngOnInit(): void {
    void this.readChecks();
  }

  protected async readChecks(): Promise<void> {
    try {
      const checks = await this.bridge.invoke<SandboxCheck[]>("sandbox_checks");
      this.checks.set(Array.isArray(checks) ? checks : []);
    } catch {
      this.checks.set([]);
    }
  }

  protected setProfile(profile: unknown): void {
    void this.store.setSandbox({
      ...this.settings().sandbox,
      profile: profile as SandboxProfile,
    });
  }

  protected setHosts(event: Event): void {
    const input = event.target as HTMLInputElement;
    const hosts = input.value
      .split(/[\s,]+/)
      .map((h) => h.trim().toLowerCase())
      .filter(Boolean);
    void this.store.setSandbox({ ...this.settings().sandbox, hosts });
  }

  protected openGuide(): void {
    void this.bridge.openUrl(SANDBOX_GUIDE);
  }
}
