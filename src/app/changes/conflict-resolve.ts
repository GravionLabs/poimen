import { Injectable, computed, inject, signal } from "@angular/core";
import { AgentPrompts, promptMessage, promptSucceeded } from "../core/agent-prompt";
import { HOOK_AGENT_KINDS } from "../core/backend";
import { PaneActions } from "../core/pane-actions";
import { parseHarnesses } from "../core/settings";
import { StartGate } from "../core/start-gate";
import { TauriBridge } from "../core/tauri";
import { Changes } from "./changes";
import { parseConflicts } from "./conflict-markers";
import { buildConflictPrompt } from "./conflict-prompt";
import { LineComments } from "./line-comments";

/**
 * "Resolve with agent" (#1328): prompts the agent of the worktree (the picked one when there are
 * several), or starts one with the first available harness, as the GitHub tab does, then prompts
 * it. The prompt is built here, so the config format does not widen. Provided per Changes tab.
 */
@Injectable()
export class ConflictResolve {
  private readonly changes = inject(Changes);
  private readonly comments = inject(LineComments);
  private readonly prompts = inject(AgentPrompts);
  private readonly panes = inject(PaneActions);
  private readonly bridge = inject(TauriBridge);
  private readonly gate = inject(StartGate);

  readonly busy = signal(false);
  readonly message = signal<string | null>(null);
  /** Why the entries are off now; `null` when they work. */
  readonly blocked = computed<string | null>(() => {
    if (this.busy()) return "Sending…";
    if (this.comments.agents().length > 1 && !this.comments.target())
      return "Pick the agent in the comments panel";
    return null;
  });

  /** Resolves `paths` (the conflicted files of the list when omitted). */
  async resolve(paths?: readonly string[]): Promise<boolean> {
    if (this.busy()) return false;
    const files =
      paths ??
      this.changes
        .files()
        .filter((f) => f.conflicted)
        .map((f) => f.path);
    if (!files.length) return false;
    this.busy.set(true);
    this.message.set(null);
    try {
      const target = this.comments.target() ?? (await this.start());
      if (!target) return false;
      const sides = await this.sides(files);
      const text = buildConflictPrompt({
        operation: this.changes.operation(),
        paths: files,
        ...sides,
        base: this.changes.list()?.base ?? "HEAD",
      });
      const outcome = await this.prompts.send(target, text);
      if (!promptSucceeded(outcome)) {
        this.message.set(promptMessage(outcome));
        return false;
      }
      return true;
    } finally {
      this.busy.set(false);
    }
  }

  /** The labels of the conflict markers of the first file; best effort. */
  private async sides(
    paths: readonly string[],
  ): Promise<{ current: string | null; incoming: string | null }> {
    try {
      const content = await this.changes.fetchFile(paths[0]!);
      if (content.state !== "text") return { current: null, incoming: null };
      const first = parseConflicts(content.new)[0];
      return {
        current: first?.currentLabel || null,
        incoming: first?.incomingLabel || null,
      };
    } catch {
      return { current: null, incoming: null };
    }
  }

  /** Starts an agent in the directory (first available harness); the pane id, else `null`. */
  private async start(): Promise<string | null> {
    try {
      const harness = parseHarnesses(await this.bridge.invoke<unknown>("get_harnesses")).find(
        (h) => h.available,
      );
      if (!harness) {
        this.message.set("No agent harness is available.");
        return null;
      }
      const [program = harness.id, ...base] = harness.command;
      const hooked = HOOK_AGENT_KINDS.includes(harness.id) || harness.command.length === 0;
      const kind = hooked ? harness.id : program;
      const args = hooked ? [] : base;
      if (!(await this.gate.confirm([{ program: kind, args }]))) return null;
      const pane = await this.panes.openTerminalIn(this.changes.dir());
      if (!pane) {
        this.message.set("The terminal for the agent was not created.");
        return null;
      }
      await this.bridge.invoke("agent_start", {
        terminalId: pane.terminal_id,
        kind,
        name: "Resolve conflicts",
        args,
      });
      return pane.terminal_id;
    } catch (err) {
      this.message.set(`Could not start the agent: ${String(err)}`);
      return null;
    }
  }
}
