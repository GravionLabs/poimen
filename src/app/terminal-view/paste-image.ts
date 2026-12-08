import type { Injector } from "@angular/core";
import { FileTransfers } from "../core/file-transfers";
import { Machines } from "../core/machines";
import { isWindows } from "../core/settings";
import type { Terminal } from "../core/snapshot";
import { SpaceActions } from "../core/space-actions";
import { TauriBridge } from "../core/tauri";
import { dropAction, imagePasteRefusal, quotePaths, savableImage, type RemotePane } from "./drop";

/** What a pasted image or dropped files need from their view. */
export interface PasteView {
  /** Whether the view still controls an open stream (checked before and after the save). */
  controls: () => boolean;
  paste: (text: string) => void;
}

/** A view with the services of a paste. */
export interface PasteIo extends PasteView {
  tauri: Pick<TauriBridge, "invokeRaw">;
  notify: (text: string) => void;
  /** The machine of a remote pane; `null` for a local one. */
  remote: RemotePane | null;
  /** Sends local files to a machine; their paths there. */
  send: (machine: string, paths: readonly string[]) => Promise<string[]>;
}

/** The services of a paste into `pane`, for its view. */
export function pasteIo(injector: Injector, pane: Terminal, view: PasteView): PasteIo {
  return {
    ...view,
    tauri: injector.get(TauriBridge),
    notify: (text) => injector.get(SpaceActions).notify(text),
    remote: pane.machine ? remotePane(injector, pane.machine) : null,
    send: (machine, paths) => injector.get(FileTransfers).send(machine, paths),
  };
}

function remotePane(injector: Injector, machine: string): RemotePane {
  const status = injector
    .get(Machines)
    .machines()
    .find((m) => m.name === machine);
  const tooOld = status?.state === "incompatible" && status.serverProtocol < status.appProtocol;
  return { machine, tooOld };
}

/** Sends local files to the machine of the pane and types their quoted paths there (#1013). */
async function sendAndType(
  paths: readonly string[],
  machine: string,
  what: string,
  io: PasteIo,
): Promise<void> {
  try {
    const sent = await io.send(machine, paths);
    // The paths are the machine's own: those of a Windows machine (ADR 0035) start with a drive.
    const windows = sent.every((path) => /^[a-z]:[\\/]/i.test(path));
    if (io.controls()) io.paste(quotePaths(sent, windows));
    else io.notify(`This terminal is read-only now: ${what} not typed.`);
  } catch (e) {
    io.notify(`Nothing was typed, ${what} not sent to ${machine}: ${e}`);
  }
}

/** Dropped files type their quoted paths (#905); on a remote pane they are sent there first. */
export async function dropFiles(paths: readonly string[], io: PasteIo): Promise<void> {
  const action = dropAction(paths, {
    remote: io.remote,
    control: io.controls(),
    windows: isWindows(),
  });
  if (!action) return;
  if (action.kind === "refuse") io.notify(action.notice);
  else if (action.kind === "type") io.paste(action.text);
  else await sendAndType(paths, action.machine, "the dropped files were", io);
}

/** A pasted image is saved by the backend and its quoted path typed like a drop (#906). */
export async function pasteImage(blob: Blob, mime: string, io: PasteIo): Promise<void> {
  const refusal = imagePasteRefusal({
    remote: io.remote,
    control: io.controls(),
  });
  if (refusal) return io.notify(refusal);
  if (!savableImage(mime)) {
    return io.notify("This image type cannot be pasted (png, jpeg, gif, webp).");
  }
  let path: string;
  try {
    const bytes = new Uint8Array(await blob.arrayBuffer());
    path = await io.tauri.invokeRaw<string>("paste_image", bytes, {
      "x-mime": mime,
    });
  } catch (e) {
    return io.notify(`The pasted image was not saved: ${e}`);
  }
  if (io.remote) return sendAndType([path], io.remote.machine, "the pasted image was", io);
  if (io.controls()) io.paste(quotePaths([path], isWindows()));
}
