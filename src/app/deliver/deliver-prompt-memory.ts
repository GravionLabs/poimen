import { Injectable, inject } from "@angular/core";
import { UI_STORAGE } from "../core/ui-state";

export const DELIVER_PROMPT_KEY = "poimen.deliver-prompt";

/** The values "Agent with prompt" of the deliver dialog was last started with. */
export interface PromptValues {
  prompt: string;
  /** Empty for the default harness. */
  harness: string;
  /** Empty for the harness's default model. */
  model: string;
  where: "root" | "worktree";
}

export const EMPTY_PROMPT: PromptValues = { prompt: "", harness: "", model: "", where: "root" };

function text(value: unknown): string {
  return typeof value === "string" ? value : "";
}

/**
 * Remembers those values per repository root. UI state of this Mac (local storage, like
 * `UiState`), not `config.json`.
 */
@Injectable({ providedIn: "root" })
export class DeliverPromptMemory {
  private readonly storage = inject(UI_STORAGE);

  load(root: string): PromptValues {
    const value = this.all()[root] as Record<string, unknown> | undefined;
    if (!value) return EMPTY_PROMPT;
    return {
      prompt: text(value["prompt"]),
      harness: text(value["harness"]),
      model: text(value["model"]),
      where: value["where"] === "worktree" ? "worktree" : "root",
    };
  }

  save(root: string, values: PromptValues): void {
    try {
      this.storage?.setItem(DELIVER_PROMPT_KEY, JSON.stringify({ ...this.all(), [root]: values }));
    } catch {
      // storage full or blocked: the values just do not persist
    }
  }

  private all(): Record<string, unknown> {
    try {
      const parsed: unknown = JSON.parse(this.storage?.getItem(DELIVER_PROMPT_KEY) ?? "{}");
      return typeof parsed === "object" && parsed !== null
        ? (parsed as Record<string, unknown>)
        : {};
    } catch {
      return {};
    }
  }
}
