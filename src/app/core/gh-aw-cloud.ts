import { Injectable, Injector, inject, signal } from "@angular/core";
import { CloudRuns, type CloudRepo, type CloudRun } from "../deliver/cloud-runs";
import type { BackendEvent } from "./backend";
import { EditorTabs } from "./editor-tabs";
import { NotificationCenter } from "./notification-center";
import { ScriptRuns } from "./script-runs";
import type { ScriptRow } from "./scripts";
import { splitId } from "./snapshot";
import { SpaceActions } from "./space-actions";
import { SpacesStore } from "./spaces-store";
import { TauriBridge } from "./tauri";

export const NOT_COMPILED = "not compiled: run `gh aw compile` and push";
export const LOCAL_ONLY = "local spaces only";
export const INSTALL_HINT = "gh extension install github/gh-aw";

/** Why the workflow does not run on GitHub from a space; `null` when it can. */
export function runOnGitHubBlock(row: ScriptRow, spaceId: string): string | null {
  return trialBlock(spaceId) ?? (row.compiled ? null : NOT_COMPILED);
}

/** Why a workflow is not tried from a space; `null` when it can. */
export function trialBlock(spaceId: string): string | null {
  return splitId(spaceId).machine === undefined ? null : LOCAL_ONLY;
}

interface Info {
  /** `owner/name`. */
  repo: string;
  trialRepo?: string | null;
}

type Outcome =
  | { status: "started"; url: string | null }
  | { status: "trial"; terminalId: string; resultDir: string }
  | { status: "extensionMissing" };

/** The write to GitHub that waits for its confirmation. */
export type CloudAsk =
  | {
      kind: "run";
      workflow: string;
      engine: string;
      repo: string;
      dir: string;
      file: string;
      inputs: Record<string, string>;
    }
  | {
      kind: "trial";
      workflow: string;
      engine: string;
      repo: string;
      trialRepo: string;
      spaceId: string;
      dir: string;
      file: string;
      triggerContext?: string;
    }
  | { kind: "cancel"; workflow: string; repo: string; dir: string; runId: number };

/**
 * Runs, tries and cancels gh-aw workflows on GitHub (#1892). Every write waits in `ask` for the
 * confirmation dialog; `gh_aw_cloud.rs` builds the `gh` arguments and runs them.
 */
@Injectable({ providedIn: "root" })
export class GhAwCloud {
  private readonly bridge = inject(TauriBridge);
  private readonly spaces = inject(SpaceActions);
  private readonly store = inject(SpacesStore);
  private readonly notifications = inject(NotificationCenter);
  private readonly tabs = inject(EditorTabs, { optional: true });
  /** Asked for on use: `ScriptRuns` persists UI state, `CloudRuns` starts polling. */
  private readonly injector = inject(Injector);

  private readonly _ask = signal<CloudAsk | null>(null);
  /** The confirmation that is open; `null` when none. */
  readonly ask = this._ask.asReadonly();

  /** Panes of trials that are on, by terminal id, with the directory of their result. */
  private readonly trials = new Map<string, string>();
  /** Exits seen for a terminal not yet known as a trial: the end can come before the start. */
  private readonly early = new Map<string, number | null | undefined>();
  private starting = 0;
  private listening = false;

  /** "Run on GitHub": the inputs of the workflow, then the confirmation. */
  run(row: ScriptRow, spaceId: string, dir: string): void {
    const blocked = runOnGitHubBlock(row, spaceId);
    if (blocked) {
      this.spaces.notify(`${row.name}: ${blocked}`);
      return;
    }
    this.injector.get(ScriptRuns).askInputs(row, spaceId, dir, {
      heading: `Run on GitHub: ${row.name}`,
      action: "Continue",
      run: (inputs) => void this.askRun(row, dir, inputs),
    });
  }

  private async askRun(row: ScriptRow, dir: string, inputs: Record<string, string>): Promise<void> {
    const info = await this.info(row.name, dir, false);
    if (!info) return;
    this._ask.set({
      kind: "run",
      workflow: row.name,
      engine: row.harness ?? "unknown",
      repo: info.repo,
      dir,
      file: row.fileName,
      inputs,
    });
  }

  /** "Try in a scratch repository"; `triggerContext` is the URL of the chosen issue or PR. */
  async trial(
    row: ScriptRow,
    spaceId: string,
    dir: string,
    triggerContext?: string,
  ): Promise<void> {
    const blocked = trialBlock(spaceId);
    if (blocked) {
      this.spaces.notify(`${row.name}: ${blocked}`);
      return;
    }
    const info = await this.info(row.name, dir, true);
    if (!info?.trialRepo) return;
    this._ask.set({
      kind: "trial",
      workflow: row.name,
      engine: row.harness ?? "unknown",
      repo: info.repo,
      trialRepo: info.trialRepo,
      spaceId,
      dir,
      file: row.fileName,
      ...(triggerContext ? { triggerContext } : {}),
    });
  }

  /** "Cancel run" of a cloud run that is not finished. */
  cancelRun(repo: CloudRepo, run: CloudRun): void {
    this._ask.set({
      kind: "cancel",
      workflow: run.workflow,
      repo: repo.name,
      dir: repo.root,
      runId: run.id,
    });
  }

  /** Cancel or Escape of the confirmation: nothing is written. */
  dismiss(): void {
    this._ask.set(null);
  }

  /** The confirming button: the write starts. */
  async confirm(): Promise<void> {
    const ask = this._ask();
    this._ask.set(null);
    if (!ask) return;
    if (ask.kind === "run") await this.startRun(ask);
    else if (ask.kind === "trial") await this.startTrial(ask);
    else await this.cancel(ask);
  }

  private async info(workflow: string, dir: string, trial: boolean): Promise<Info | null> {
    try {
      return await this.bridge.invoke<Info>("gh_aw_cloud_info", { dir, trial });
    } catch (err) {
      this.spaces.fail(`${workflow}: ${errorText(err)}`);
      return null;
    }
  }

  private async startRun(ask: Extract<CloudAsk, { kind: "run" }>): Promise<void> {
    const { workflow, repo, dir, file, inputs } = ask;
    let outcome: Outcome;
    try {
      outcome = await this.bridge.invoke<Outcome>("gh_aw_cloud_run", { dir, file, inputs });
    } catch (err) {
      this.spaces.fail(`${workflow} did not start: ${errorText(err)}`);
      return;
    }
    if (outcome.status === "extensionMissing") {
      this.hint();
      return;
    }
    if (outcome.status !== "started") return;
    const message = `Started ${workflow} on GitHub Actions`;
    if (outcome.url) {
      const link = { url: outcome.url, label: "Open run" };
      this.notifications.recordLink(repo, message, link, Date.now());
    }
    this.spaces.notify(message);
  }

  private async startTrial(ask: Extract<CloudAsk, { kind: "trial" }>): Promise<void> {
    const { workflow, spaceId, dir, file, triggerContext } = ask;
    // Before the start, so a trial that ends at once is still seen.
    this.listen();
    this.starting++;
    let outcome: Outcome | null = null;
    try {
      outcome = await this.bridge.invoke<Outcome>("gh_aw_cloud_trial", {
        spaceId,
        dir,
        file,
        ...(triggerContext ? { triggerContext } : {}),
      });
    } catch (err) {
      this.spaces.fail(`${workflow}: the trial did not start: ${errorText(err)}`);
    }
    this.starting--;
    if (outcome?.status === "trial") {
      const { terminalId, resultDir } = outcome;
      if (this.early.has(terminalId)) void this.ended(resultDir, this.early.get(terminalId));
      else this.trials.set(terminalId, resultDir);
    } else if (outcome?.status === "extensionMissing") this.hint();
    if (this.starting === 0) this.early.clear();
    if (outcome?.status === "trial") await this.store.refresh();
  }

  private async cancel(ask: Extract<CloudAsk, { kind: "cancel" }>): Promise<void> {
    const { workflow, dir, runId } = ask;
    try {
      await this.bridge.invoke("gh_aw_cloud_cancel", { dir, runId });
    } catch (err) {
      this.spaces.fail(`${workflow} was not cancelled: ${errorText(err)}`);
      return;
    }
    this.spaces.notify(`Cancel of ${workflow} requested`);
    await this.injector.get(CloudRuns).poll();
  }

  private hint(): void {
    this.spaces.notify(`Install the gh aw extension: ${INSTALL_HINT}`);
  }

  private listen(): void {
    if (this.listening) return;
    this.listening = true;
    void this.bridge.listen<BackendEvent>("backend", (event) => {
      if (event.kind !== "terminal.exited") return;
      const id = event.data?.terminal_id;
      if (id === undefined) return;
      const code = (event.data as { exit_code?: number | null }).exit_code;
      const resultDir = this.trials.get(id);
      if (resultDir === undefined) {
        if (this.starting > 0) this.early.set(id, code);
        return;
      }
      this.trials.delete(id);
      void this.ended(resultDir, code);
    });
  }

  /** A trial that exited with 0 opens the result file it wrote. */
  private async ended(dir: string, code: number | null | undefined): Promise<void> {
    if (code !== 0) return;
    try {
      const path = await this.bridge.invoke<string | null>("gh_aw_cloud_result", { dir });
      if (path) this.tabs?.openPreview(path);
      else this.spaces.notify("The trial wrote no result file");
    } catch (err) {
      this.spaces.fail(`The result of the trial cannot be opened: ${errorText(err)}`);
    }
  }
}

/** The text of an error of a command. */
function errorText(err: unknown): string {
  const reason = err && typeof err === "object" && "message" in err ? err.message : err;
  return String(reason);
}
