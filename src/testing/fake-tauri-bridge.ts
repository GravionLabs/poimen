import type { Channel } from "@tauri-apps/api/core";
import type { DragDrop, TauriBridge, Unlisten } from "../app/core/tauri";

type Args = Record<string, unknown>;

/**
 * The {@link TauriBridge} of the specs, provided by injection:
 * `{ provide: TauriBridge, useValue: tauri }`. It answers commands, records calls and emits events,
 * all in memory.
 */
export class FakeTauriBridge implements TauriBridge {
  readonly nativeMenu = true;
  /** Every URL given to {@link openUrl}. */
  readonly opened: string[] = [];

  private readonly answers = new Map<string, (args?: Args) => unknown>();
  private readonly handlers = new Map<string, Set<(payload: unknown) => void>>();
  private log: { command: string; args: Args | undefined }[] = [];

  /** Sets how `command` answers (a thrown error rejects the call). */
  answer(command: string, fn: (args?: Args) => unknown): void {
    this.answers.set(command, fn);
  }

  /** The arguments of every call of `command`, in order. */
  calls(command: string): (Args | undefined)[] {
    return this.log.filter((call) => call.command === command).map((call) => call.args);
  }

  /** Forgets the recorded calls; answers and listeners stay. */
  clearCalls(): void {
    this.log = [];
  }

  /** Calls every listener of `event` with `payload`. */
  emit(event: string, payload: unknown): void {
    this.handlers.get(event)?.forEach((handler) => handler(payload));
  }

  /** Back to no answers, listeners, calls and opened URLs. */
  reset(): void {
    this.answers.clear();
    this.handlers.clear();
    this.opened.length = 0;
    this.clearCalls();
  }

  /** A command without an answer resolves to `undefined`. */
  async invoke<T>(command: string, args?: Args): Promise<T> {
    this.log.push({ command, args });
    const answer = this.answers.get(command);
    if (!answer) return undefined as T;
    return (await answer(args)) as T;
  }

  /** Recorded and answered like {@link invoke}, with `{ body, headers }` as the arguments. */
  invokeRaw<T>(command: string, body: Uint8Array, headers: Record<string, string>): Promise<T> {
    return this.invoke<T>(command, { body, headers });
  }

  /** A test pushes messages through `onmessage`. */
  channel<T>(onMessage: (message: T) => void): Channel<T> {
    return { onmessage: onMessage } as unknown as Channel<T>;
  }

  async openUrl(url: string): Promise<void> {
    this.opened.push(url);
  }

  async setBadgeCount(): Promise<void> {}

  /** The native dialogs are cancelled. */
  async pickDirectory(): Promise<string | null> {
    return null;
  }

  async pickJsonFile(): Promise<string | null> {
    return null;
  }

  async pickSaveFile(): Promise<string | null> {
    return null;
  }

  async listen<T>(event: string, handler: (payload: T) => void): Promise<Unlisten> {
    const listeners = this.handlers.get(event) ?? new Set();
    this.handlers.set(event, listeners);
    listeners.add(handler as (payload: unknown) => void);
    return () => void listeners.delete(handler as (payload: unknown) => void);
  }

  /** Drag-and-drop events arrive by `emit("drag-drop", event)`. */
  onDragDrop(handler: (event: DragDrop) => void): Promise<Unlisten> {
    return this.listen("drag-drop", handler);
  }
}
