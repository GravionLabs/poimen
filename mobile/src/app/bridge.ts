import { Injectable } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Format, requestPermissions, scan } from "@tauri-apps/plugin-barcode-scanner";

/** The state of a machine's connection (`link::Status` of the Rust core). */
export type MachineStatus =
  | { state: "connecting" }
  | { state: "connected"; version: string }
  | { state: "waiting"; error: string; retryInMs: number };

/** A paired machine (`app::MachineView`). */
export interface Machine {
  machineId: string;
  name: string;
  relayUrl: string;
  /** Milliseconds since the epoch; `null` before the first session. */
  lastSeen: number | null;
  status: MachineStatus;
}

/** A pairing that reached its check code (`app::PairStarted`). */
export interface PairStarted {
  offerId: string;
  machineId: string;
  checkCode: string;
  expiresAt: number;
}

export type PairOutcome = "confirmed" | "refused";

/** The only place that talks to the Rust core and the camera. */
@Injectable({ providedIn: "root" })
export class Bridge {
  listMachines(): Promise<Machine[]> {
    return invoke<Machine[]>("list_machines");
  }

  /** Runs the pairing handshake for the offer `uri`; rejects with the reason as a string. */
  pairStart(uri: string, deviceName: string): Promise<PairStarted> {
    return invoke<PairStarted>("pair_start", { uri, deviceName });
  }

  /** Resolves when the user confirmed on the machine, or the offer ended. */
  pairWait(offerId: string): Promise<PairOutcome> {
    return invoke<PairOutcome>("pair_wait", { offerId });
  }

  /** Calls `changed` whenever the machines or their connections change; resolves to the stop. */
  onMachinesChanged(changed: () => void): Promise<() => void> {
    return listen("machines-changed", changed);
  }

  /** Scans a QR code with the camera; its text. */
  async scanQrCode(): Promise<string> {
    const permission = await requestPermissions();
    if (permission !== "granted") throw new Error("The camera permission was not granted.");
    const scanned = await scan({ formats: [Format.QRCode] });
    return scanned.content;
  }
}
