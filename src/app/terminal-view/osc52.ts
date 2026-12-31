import type { Injector } from "@angular/core";
import type { Terminal as XTerm } from "@xterm/xterm";
import type { Mode } from "../core/backend";
import { SpaceActions } from "../core/space-actions";
import { TauriBridge } from "../core/tauri";

/** The longest text a program can copy, in bytes; the TUI has the same limit (`grid.rs`). */
const MAX_COPY = 1024 * 1024;

/** The view a program's output is shown in. */
export interface CopyView {
  mode: Mode;
  /** The output is new, not a snapshot of what was shown before. */
  live: boolean;
  visible: boolean;
}

/**
 * The text an OSC 52 sequence (`<selection>;<base64>`) puts on the clipboard, `null` for none:
 * only new output of a visible view opened for input copies. A query (`?`) is no base64, so it
 * gives `null` like everything else that is invalid.
 */
export function copiedText(payload: string, view: CopyView): string | null {
  if (view.mode !== "control" || !view.live || !view.visible) return null;
  const at = payload.indexOf(";");
  const selection = payload.slice(0, at);
  if (at < 0 || (selection !== "" && !selection.includes("c"))) return null;
  const base64 = payload.slice(at + 1);
  if (base64.length > Math.ceil(MAX_COPY / 3) * 4) return null;
  try {
    const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
    if (bytes.length > MAX_COPY) return null;
    return new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(bytes) || null;
  } catch {
    return null;
  }
}

/**
 * Lets the programs in `term` write the clipboard of this machine with OSC 52. The host writes it
 * (`clipboard.rs`), because the webview may refuse a write without a click. Nothing is ever sent
 * back, so a program cannot read the clipboard.
 */
export function copyFromProgram(term: XTerm, injector: Injector, view: () => CopyView): void {
  term.parser.registerOscHandler(52, (payload) => {
    const text = copiedText(payload, view());
    if (text !== null) void write(text, injector);
    return true;
  });
}

async function write(text: string, injector: Injector): Promise<void> {
  try {
    await injector.get(TauriBridge).invoke("clipboard_write_text", { text });
  } catch (e) {
    const notice = `The text the program copied is not on the clipboard: ${String(e)}`;
    injector.get(SpaceActions).notify(notice, "error");
  }
}
