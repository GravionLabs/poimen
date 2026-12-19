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
import { SANDBOX_GUIDE, SANDBOX_USERNS_GUIDE, SANDBOX_WSL_GUIDE } from "../deliver/sandbox-guide";
import { SandboxStatusLine } from "../machines-page/sandbox-status";
import { FixCommand } from "../ui/fix-command/fix-command";
import { SandboxSetupDialog } from "./sandbox-setup-dialog";

/** One check of `poimen doctor` (`sandbox_checks.rs`). */
export interface SandboxCheck {
  id: string;
  ok: boolean;
  detail: string;
  fix?: string | null;
}

export interface SetupStep {
  id: string;
  name: string;
  status: "ok" | "missing" | "waiting" | "failed";
  severity: "success" | "warn" | "secondary" | "danger";
  detail: string;
  fix: string | null;
}

const SRT = "sandbox-srt";
const USERNS = "sandbox-userns";

/** The steps in the order to take them: the system packages, `srt`, then the test run. */
const STEPS: readonly [id: string, name: string][] = [
  ["sandbox-bwrap", "bubblewrap"],
  ["sandbox-socat", "socat"],
  ["sandbox-rg", "ripgrep"],
  [SRT, "srt"],
  [USERNS, "User namespaces"],
];

/**
 * The checks as ordered steps. The doctor skips the test run exactly while another check is not
 * ok, so that one waits; alone it has failed.
 */
function setupSteps(checks: readonly SandboxCheck[], srtVersion: string): SetupStep[] {
  const order = (id: string) => {
    const at = STEPS.findIndex(([step]) => step === id);
    return at < 0 ? STEPS.length : at;
  };
  const blocked = checks.some((c) => c.id !== USERNS && !c.ok);
  return [...checks]
    .sort((a, b) => order(a.id) - order(b.id))
    .map((c): SetupStep => {
      const known = STEPS[order(c.id)]?.[1] ?? c.id;
      const name = c.id === SRT && srtVersion ? `${known} ${srtVersion}` : known;
      const step = { id: c.id, name, detail: c.detail, fix: c.fix ?? null };
      if (c.ok) return { ...step, status: "ok", severity: "success" };
      if (c.id !== USERNS) return { ...step, status: "missing", severity: "warn" };
      return blocked
        ? { ...step, status: "waiting", severity: "secondary", detail: "waits for the steps above" }
        : { ...step, status: "failed", severity: "danger" };
    });
}

/**
 * Settings > Sandbox > Setup (ADR 0044, experimental): the sandbox checks of `poimen doctor` for
 * this computer as numbered steps, and `srt` of each machine with its setup.
 */
@Component({
  selector: "app-sandbox-setup-page",
  imports: [FixCommand, HxButton, HxMessage, HxTag, SandboxSetupDialog, SandboxStatusLine],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./sandbox-setup-page.html",
  styleUrls: ["./editor-base.css", "./sandbox-page.css"],
})
export class SandboxSetupPage implements OnInit {
  private readonly bridge = inject(TauriBridge);
  private readonly setup = inject(SandboxSetup);
  protected readonly machines = inject(Machines);

  private readonly checks = signal<SandboxCheck[]>([]);
  protected readonly reading = signal(false);
  protected readonly error = signal<string | null>(null);
  private readonly here = computed(() => this.setup.entries()[THIS_COMPUTER]);
  protected readonly unavailable = computed(() => this.here()?.status?.state === "unsupported");
  /** Whether the `srt` step has the setup button, which replaces the command of the check. */
  protected readonly offersSetup = computed(() => this.here()?.status?.state === "missing");
  protected readonly steps = computed(() =>
    setupSteps(this.checks(), this.here()?.status?.version ?? ""),
  );
  protected readonly summary = computed(() => {
    const steps = this.steps();
    const open = steps.filter((s) => s.status === "missing" || s.status === "failed").length;
    if (!open) return "The sandbox is ready on this computer";
    return `${open} of ${steps.length} ${steps.length === 1 ? "step" : "steps"} open`;
  });
  /** The number of the latest read; an older answer is dropped. */
  private latest = 0;

  ngOnInit(): void {
    void this.machines.refresh();
    void this.setup.check(THIS_COMPUTER);
    void this.readChecks();
  }

  protected checkAgain(): void {
    void this.setup.check(THIS_COMPUTER);
    void this.readChecks();
  }

  protected async readChecks(): Promise<void> {
    const read = ++this.latest;
    this.reading.set(true);
    let checks: SandboxCheck[] = [];
    let error: string | null = null;
    try {
      const answer = await this.bridge.invoke<SandboxCheck[]>("sandbox_checks");
      checks = Array.isArray(answer) ? answer : [];
    } catch (e) {
      error = String(e);
    }
    if (read !== this.latest) return;
    this.checks.set(checks);
    this.error.set(error);
    this.reading.set(false);
  }

  protected openGuide(): void {
    void this.bridge.openUrl(SANDBOX_GUIDE);
  }

  protected openUsernsGuide(): void {
    void this.bridge.openUrl(SANDBOX_USERNS_GUIDE);
  }

  protected openWslGuide(): void {
    void this.bridge.openUrl(SANDBOX_WSL_GUIDE);
  }
}
