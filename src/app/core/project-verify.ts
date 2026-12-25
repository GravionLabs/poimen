import { Injectable, inject } from "@angular/core";
import type { Terminal } from "./snapshot";
import { SpaceActions } from "./space-actions";
import { SpacesStore } from "./spaces-store";
import { TauriBridge } from "./tauri";
import { isUnknownMethod } from "./terminal-resources";

/** Wire shape of `VerifyStarted` (`poimen-protocol`, `verify.rs`). */
export interface VerifyStarted {
  state: "started" | "none" | "untrusted" | "sandboxed" | "running";
  terminal?: string;
}

/** Why nothing runs, per state of the answer. */
const NOT_RUN: Record<Exclude<VerifyStarted["state"], "started">, string> = {
  none: "This project has no verify command.",
  untrusted:
    "The project file is not trusted, so the verify did not run. Create a space for the project to review and trust its commands.",
  sandboxed: "The verify did not run, because a sandboxed agent could change the files it uses.",
  running: "A verify of this pane is already running.",
};

/** "Project: Verify" and "Run verify": the `verify` of the project of a pane (`pane_verify`). */
@Injectable({ providedIn: "root" })
export class ProjectVerify {
  private readonly bridge = inject(TauriBridge);
  private readonly spaces = inject(SpaceActions);
  private readonly store = inject(SpacesStore);

  /** Runs it for `paneId`; resolves to the pane of the verify when it started. */
  async run(paneId: string | undefined): Promise<Terminal | undefined> {
    if (!paneId) {
      this.spaces.notify("Project: Verify: there is no active pane");
      return undefined;
    }
    let answer: VerifyStarted;
    try {
      answer = await this.bridge.invoke<VerifyStarted>("pane_verify", { terminalId: paneId });
    } catch (err) {
      this.spaces.notify(
        isUnknownMethod(err)
          ? "The server of this pane does not know the verify yet. Update it."
          : `Project: Verify failed: ${String(err)}`,
        "error",
      );
      return undefined;
    }
    if (answer.state !== "started") {
      this.spaces.notify(NOT_RUN[answer.state]);
      return undefined;
    }
    await this.store.refresh();
    return answer.terminal ? this.store.pane(answer.terminal) : undefined;
  }
}
