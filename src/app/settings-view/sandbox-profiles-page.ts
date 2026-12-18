import {
  ChangeDetectionStrategy,
  Component,
  computed,
  effect,
  inject,
  signal,
  untracked,
} from "@angular/core";
import { HxField, HxMessage, HxSelect } from "@gravionlabs/helix-ui";
import { SettingsStore, type SandboxProfile } from "../core/settings";
import { paneDir } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";

/** A task mode or agent script that sets a profile (`sandbox_sources.rs`). */
export interface SandboxUse {
  kind: "mode" | "script";
  name: string;
  profile: string;
  source: string;
}

/** A triggered gh-aw workflow and the profile of its triggered runs. */
export interface SandboxWorkflow {
  root: string;
  path: string;
  profile: string;
}

/**
 * Settings > Sandbox > Profiles (ADR 0044): the default profile, what else sets one (read only) and
 * `triggers.workflowSandbox`.
 */
@Component({
  selector: "app-sandbox-profiles-page",
  imports: [HxField, HxMessage, HxSelect],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./sandbox-profiles-page.html",
  styleUrls: ["./editor-base.css", "./sandbox-page.css"],
})
export class SandboxProfilesPage {
  private readonly store = inject(SettingsStore);
  private readonly bridge = inject(TauriBridge);
  private readonly spaces = inject(SpacesStore);

  protected readonly settings = this.store.settings;
  protected readonly writeError = this.store.writeError;
  protected readonly profiles = [
    { label: "none: as you", value: "none" },
    { label: "worktree: writes in the worktree, listed hosts only", value: "worktree" },
    { label: "offline: the harness API only", value: "offline" },
  ];
  protected readonly uses = signal<readonly SandboxUse[]>([]);
  protected readonly workflows = signal<readonly SandboxWorkflow[]>([]);
  protected readonly readError = signal("");
  protected readonly workflowError = signal("");

  /** The directories of the panes of this computer: their repositories are read. */
  private readonly dirs = computed(() => {
    const dirs = this.spaces
      .snapshot()
      .terminals.flatMap((t) => (t.machine ? [] : (paneDir(t) ?? [])));
    return [...new Set(dirs)].sort().join("\n");
  });

  constructor() {
    // Read again when the settings or the open repositories change.
    effect(() => {
      this.settings();
      const dirs = this.dirs();
      untracked(() => void this.read(dirs ? dirs.split("\n") : []));
    });
  }

  private async read(dirs: string[]): Promise<void> {
    try {
      const sources = await this.bridge.invoke<{
        uses?: SandboxUse[];
        workflows?: SandboxWorkflow[];
      } | null>("sandbox_sources", { dirs });
      this.uses.set(sources?.uses ?? []);
      this.workflows.set(sources?.workflows ?? []);
      this.readError.set("");
    } catch (e) {
      this.readError.set(String(e));
    }
  }

  protected setProfile(profile: unknown): void {
    void this.store.setSandbox({ ...this.settings().sandbox, profile: profile as SandboxProfile });
  }

  /** Writes one workflow's profile; a failed write puts the value back. */
  protected async setWorkflow(workflow: SandboxWorkflow, value: unknown): Promise<void> {
    const profile = value as string;
    const put = (next: string) =>
      this.workflows.update((all) =>
        all.map((w) =>
          w.root === workflow.root && w.path === workflow.path ? { ...w, profile: next } : w,
        ),
      );
    put(profile);
    try {
      await this.bridge.invoke("set_workflow_sandbox", {
        root: workflow.root,
        path: workflow.path,
        profile,
      });
      this.workflowError.set("");
    } catch (e) {
      put(workflow.profile);
      this.workflowError.set(String(e));
    }
  }
}
