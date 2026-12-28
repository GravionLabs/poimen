import { Injectable } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Format, requestPermissions, scan } from "@tauri-apps/plugin-barcode-scanner";

/** The state of a machine's connection (`link::Status` of the Rust core). */
export type MachineStatus =
  | { state: "connecting" }
  | { state: "connected"; version: string }
  | { state: "waiting"; error: string; retryInMs: number }
  /** The device key it was paired with is lost: no connection until the user pairs again. */
  | { state: "pairAgain" }
  /** The machine closes every new session: it no longer accepts the phone. Still retried. */
  | { state: "notAccepted" };

/** A paired machine (`app::MachineView`). */
export interface Machine {
  machineId: string;
  name: string;
  relayUrl: string;
  /** Milliseconds since the epoch; `null` before the first session. */
  lastSeen: number | null;
  status: MachineStatus;
  /** When the next attempt comes while the status is `waiting`, in milliseconds since the epoch. */
  retryAt: number | null;
  /** How many connections to the machine opened in this run, `0` before the first; a new one
   * ends what the views learned on the last, also when no other status of it was seen. */
  connection: number;
}

/** A pairing that reached its check code (`app::PairStarted`). */
export interface PairStarted {
  offerId: string;
  machineId: string;
  checkCode: string;
  /** When the offer ends, in milliseconds since the epoch. */
  expiresAt: number;
}

export type PairOutcome = "confirmed" | "refused";

/** A list or an event of one machine (`app::MachineData`): the answer of `space.list` or
 * `terminal.list`, or `agent.status_changed`; the core asks a list again after any other event. */
export type MachineData =
  | { machineId: string; kind: "answer"; method: string; result: unknown }
  | { machineId: string; kind: "event"; event: string; data: unknown };

/** Why a call to a machine got no result (`machine_conn::CallError`): the machine's error, its
 * `message` verbatim, or one of the core (`not_connected`, `connection_ended`, `timeout`). */
export interface CallError {
  code: string;
  message: string;
}

/** The answer of `agent.prompt`: `refused` is `working`, `blocked`, `draft` or `no_agent`. */
export interface PromptResult {
  sent: boolean;
  refused?: string;
}

/** The answer of `agent.answer`: `refused` is `stale`, `draft` or `no_agent`. */
export interface AnswerResult {
  answered: boolean;
  refused?: string;
}

/** Whether the phone may notify: `prompt` until the user decided, `unsupported` off a phone. */
export type NotificationPermission = "granted" | "denied" | "prompt" | "unsupported";

/** The phone's own settings (`SettingsView` of `lib.rs`). */
export interface PhoneSettings {
  /** Android: the connections stay open in a foreground service while the app is hidden. */
  stayConnected: boolean;
  /** Whether this platform can stay connected in the background. */
  canStayConnected: boolean;
}

/** The only place that talks to the Rust core and the camera. */
@Injectable({ providedIn: "root" })
export class Bridge {
  listMachines(): Promise<Machine[]> {
    return invoke<Machine[]>("list_machines");
  }

  /** Forgets a machine on this phone, without telling the machine; rejects with the reason as
   * a string, and the machine then stays. */
  removeMachine(machineId: string): Promise<void> {
    return invoke<void>("remove_machine", { machineId });
  }

  /** Runs the pairing handshake for the offer `uri`; rejects with the reason as a string. */
  pairStart(uri: string, deviceName: string): Promise<PairStarted> {
    return invoke<PairStarted>("pair_start", { uri, deviceName });
  }

  /** Resolves when the user confirmed on the machine, or the offer ended. */
  pairWait(offerId: string): Promise<PairOutcome> {
    return invoke<PairOutcome>("pair_wait", { offerId });
  }

  /** Ends the pairing with the offer `uri` on the phone: its `pairStart` or `pairWait` rejects and
   * no machine is kept. Nothing happens when none is under way. */
  pairCancel(uri: string): Promise<void> {
    return invoke<void>("pair_cancel", { uri });
  }

  /** Calls `changed` whenever the machines or their connections change; resolves to the stop. */
  onMachinesChanged(changed: () => void): Promise<() => void> {
    return listen("machines-changed", changed);
  }

  /** The lists and status events the core sent before a view listened (`app::machine_data`). */
  machineData(): Promise<MachineData[]> {
    return invoke<MachineData[]>("machine_data");
  }

  /** Calls `received` with every list and event of a machine; resolves to the stop. */
  onMachineData(received: (data: MachineData) => void): Promise<() => void> {
    return listen<MachineData>("machine-data", (event) => received(event.payload));
  }

  /** Types `text` as a prompt to the agent of a terminal; rejects with a `CallError`. */
  agentPrompt(machineId: string, terminalId: string, text: string): Promise<PromptResult> {
    return invoke<PromptResult>("agent_prompt", { machineId, terminalId, text });
  }

  /** Answers the open question of an agent with one of its choices; rejects with a `CallError`. */
  agentAnswer(
    machineId: string,
    terminalId: string,
    questionId: string,
    choice: string,
  ): Promise<AnswerResult> {
    return invoke<AnswerResult>("agent_answer", { machineId, terminalId, questionId, choice });
  }

  /** The phone's settings. */
  settings(): Promise<PhoneSettings> {
    return invoke<PhoneSettings>("get_settings");
  }

  /** Starts or stops staying connected in the background; rejects with the reason as a string. */
  setStayConnected(on: boolean): Promise<PhoneSettings> {
    return invoke<PhoneSettings>("set_stay_connected", { on });
  }

  /** Whether the phone may notify; with `ask`, the user is asked when it was not decided yet. */
  notificationPermission(ask: boolean): Promise<NotificationPermission> {
    return invoke<NotificationPermission>("notification_permission", { ask });
  }

  /** Scans a QR code with the camera; its text. */
  async scanQrCode(): Promise<string> {
    const permission = await requestPermissions();
    if (permission !== "granted") throw new Error("The camera permission was not granted.");
    const scanned = await scan({ formats: [Format.QRCode] });
    return scanned.content;
  }
}
