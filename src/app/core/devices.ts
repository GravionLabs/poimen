import { Injectable, inject, signal } from "@angular/core";
import qrcode from "qrcode-generator";
import type { BackendEvent } from "./backend";
import { TauriBridge } from "./tauri";

/** A paired phone of the local server (`device.list`, ADR 0037). */
export interface PairedDevice {
  id: string;
  name: string;
  /** Milliseconds since the epoch. */
  pairedAt: number;
  /** When the server last served a connection of it; `null` before the first. */
  lastSeen: number | null;
  /** The phone may approve permission requests of agents (off by default). */
  allowApprovals: boolean;
}

/** An offer of `device.pair.start`; `uri` holds a one-time secret and goes into the QR code only. */
export interface PairingOffer {
  offerId: string;
  uri: string;
  /** Milliseconds since the epoch. */
  expiresAt: number;
}

/** A phone that ran the handshake of the offer and waits for Confirm (`device.pair_requested`). */
export interface PairingRequest {
  offerId: string;
  name: string;
  checkCode: string;
}

interface WireDevice {
  id?: unknown;
  name?: unknown;
  paired_at?: unknown;
  last_seen?: unknown;
  allow_approvals?: unknown;
}

/** One device of the wire; `null` when it lacks an id. */
export function parseDevice(raw: unknown): PairedDevice | null {
  const d = (raw ?? {}) as WireDevice;
  if (typeof d.id !== "string" || !d.id) return null;
  return {
    id: d.id,
    name: typeof d.name === "string" && d.name ? d.name : d.id,
    pairedAt: typeof d.paired_at === "number" ? d.paired_at : 0,
    lastSeen: typeof d.last_seen === "number" ? d.last_seen : null,
    allowApprovals: d.allow_approvals === true,
  };
}

/** The devices of a `device.list` answer, in the server's order. */
export function parseDeviceList(raw: unknown): PairedDevice[] {
  const devices = (raw as { devices?: unknown } | null)?.devices;
  if (!Array.isArray(devices)) return [];
  return devices.map(parseDevice).filter((d): d is PairedDevice => d !== null);
}

/** The offer of a `device.pair.start` answer; `null` when it lacks what the QR code needs. */
export function parseOffer(raw: unknown): PairingOffer | null {
  const o = (raw ?? {}) as {
    offer_id?: unknown;
    uri?: unknown;
    expires_at?: unknown;
  };
  if (typeof o.offer_id !== "string" || typeof o.uri !== "string" || !o.uri) return null;
  if (typeof o.expires_at !== "number") return null;
  return { offerId: o.offer_id, uri: o.uri, expiresAt: o.expires_at };
}

/** Whole seconds until `expiresAt`, never below zero. */
export function secondsLeft(expiresAt: number, now: number): number {
  return Math.max(0, Math.ceil((expiresAt - now) / 1000));
}

/** `seconds` as `m:ss`. */
export function countdown(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

/** A check code in two groups of three digits, as a phone shows it. */
export function groupedCode(code: string): string {
  return /^\d{6}$/.test(code) ? `${code.slice(0, 3)} ${code.slice(3)}` : code;
}

/** A QR code as SVG drawing data: `size` modules a side and one path of the dark modules. */
export interface QrDrawing {
  size: number;
  path: string;
}

/** The QR code of `text` (error correction M, smallest version that fits). */
export function qrDrawing(text: string): QrDrawing {
  const qr = qrcode(0, "M");
  qr.addData(text);
  qr.make();
  const size = qr.getModuleCount();
  let path = "";
  for (let row = 0; row < size; row++) {
    for (let col = 0; col < size; col++) {
      if (qr.isDark(row, col)) path += `M${col} ${row}h1v1h-1z`;
    }
  }
  return { size, path };
}

/** The message of a rejected command. */
export function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

/**
 * The paired phones of the local server and the pairing in progress (ADR 0037). The server owns the
 * devices; this holds what it answered and applies its pairing events. Pairing a remote machine's
 * server is out of scope.
 */
@Injectable({ providedIn: "root" })
export class Devices {
  private readonly bridge = inject(TauriBridge);

  readonly devices = signal<readonly PairedDevice[]>([]);
  readonly loading = signal(false);
  /** Why the list could not be read; `null` after a read that worked. */
  readonly loadError = signal<string | null>(null);
  readonly relayUrl = signal<string | null>(null);
  readonly offer = signal<PairingOffer | null>(null);
  readonly request = signal<PairingRequest | null>(null);
  /** The last offer ran out before a phone used it; the offer itself, with its URI, is gone. */
  readonly expired = signal(false);
  private listening = false;

  /** Reads the relay and the devices, and from the first call on applies the pairing events. */
  async load(): Promise<void> {
    if (!this.listening) {
      this.listening = true;
      void this.bridge.listen<BackendEvent>("backend", (event) => this.handle(event));
    }
    void this.bridge
      .invoke<string | null>("get_relay_url")
      .then((url) => this.relayUrl.set(url ?? null))
      .catch(() => this.relayUrl.set(null));
    await this.refresh();
  }

  /** Reads the paired devices again. */
  async refresh(): Promise<void> {
    this.loading.set(true);
    try {
      this.devices.set(parseDeviceList(await this.bridge.invoke<unknown>("device_list")));
      this.loadError.set(null);
    } catch (e) {
      this.loadError.set(errorText(e));
    } finally {
      this.loading.set(false);
    }
  }

  /** Writes `relay.url` (empty removes it); rejects with the reason of a refused URL. */
  async setRelayUrl(url: string): Promise<void> {
    const stored = await this.bridge.invoke<string | null>("set_relay_url", {
      url,
    });
    this.relayUrl.set(stored ?? null);
  }

  /** Asks the server for a new offer; a previous one is forgotten here and expires on its own. */
  async startPairing(): Promise<void> {
    const url = this.relayUrl();
    if (!url) throw new Error("Set the relay URL first.");
    const offer = parseOffer(
      await this.bridge.invoke<unknown>("device_pair_start", { relayUrl: url }),
    );
    if (!offer) throw new Error("The server sent no pairing offer.");
    this.request.set(null);
    this.expired.set(false);
    this.offer.set(offer);
  }

  /**
   * Forgets the offer on screen and has the server withdraw it, or drop the phone that waits for
   * it, so no phone pairs with an offer nobody shows any more.
   */
  cancelPairing(): void {
    const offer = this.offer();
    this.clearPairing();
    if (!offer) return;
    void this.bridge
      .invoke("device_pair_confirm", { offerId: offer.offerId, accept: false })
      // Gone already (used, answered elsewhere or expired): nothing is left to withdraw.
      .catch(() => undefined);
  }

  private clearPairing(): void {
    this.offer.set(null);
    this.request.set(null);
    this.expired.set(false);
  }

  /** Drops the offer whose time ran out, so its one-time secret leaves memory, and marks it expired. */
  expireOffer(): void {
    if (!this.offer() || this.request()) return;
    this.offer.set(null);
    this.expired.set(true);
  }

  /**
   * Adds (`accept`) or drops the phone that waits; returns the added device. The request ends
   * either way: a failed answer is not tried again, as the server has dropped the request too (or
   * no longer knew it), and the rejection carries the reason.
   */
  async confirm(accept: boolean): Promise<PairedDevice | null> {
    const request = this.request();
    if (!request) return null;
    let raw: { device?: unknown } | null;
    try {
      raw = await this.bridge.invoke<{ device?: unknown } | null>("device_pair_confirm", {
        offerId: request.offerId,
        accept,
      });
    } finally {
      this.clearPairing();
    }
    const device = parseDevice(raw?.device);
    if (device) this.devices.update((list) => [...list.filter((d) => d.id !== device.id), device]);
    return device;
  }

  /** Removes a paired phone; its open connections end at once. */
  async revoke(id: string): Promise<void> {
    await this.bridge.invoke("device_revoke", { id });
    this.devices.update((list) => list.filter((d) => d.id !== id));
  }

  /** Sets whether the phone may approve permission requests of agents. */
  async setApprovals(id: string, allowApprovals: boolean): Promise<void> {
    const device = parseDevice(
      await this.bridge.invoke<unknown>("device_set", { id, allowApprovals }),
    );
    this.devices.update((list) =>
      list.map((d) => (d.id === id ? (device ?? { ...d, allowApprovals }) : d)),
    );
  }

  /** Applies one backend event; only the events of the offer on screen change the pairing. */
  handle(event: BackendEvent): void {
    const data = event.data as {
      offer_id?: unknown;
      name?: unknown;
      check_code?: unknown;
    } | null;
    const offer = this.offer();
    switch (event.kind) {
      case "device.pair_requested":
        if (!offer || data?.offer_id !== offer.offerId) return;
        if (typeof data.check_code !== "string" || !data.check_code) return;
        this.request.set({
          offerId: offer.offerId,
          name: typeof data.name === "string" && data.name ? data.name : "A phone",
          checkCode: data.check_code,
        });
        return;
      case "device.pair_resolved":
        // Confirmed or dropped elsewhere (the console), or here: the list is read again either way.
        if (offer && data?.offer_id === offer.offerId) this.clearPairing();
        void this.refresh();
        return;
    }
  }
}
