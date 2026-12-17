// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { tauri } from "../core/tauri.mock";
import {
  Devices,
  countdown,
  groupedCode,
  parseDeviceList,
  parseOffer,
  qrDrawing,
} from "../core/devices";
import {
  dialogOf,
  expectFocusInside,
  focusOpener,
  press,
} from "../ui/dialog-shell/dialog-contract";
import { DevicesSettings } from "./devices-settings";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});
beforeEach(() => document.body.replaceChildren());
afterEach(() => {
  TestBed.resetTestingModule();
  vi.useRealTimers();
});

/** Renders the page from its template file: the specs run without the compiler transform. */
function create() {
  TestBed.resetTestingModule();
  TestBed.overrideComponent(DevicesSettings, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      styleUrls: undefined,
      template: readFileSync("src/app/settings-view/devices-settings.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(DevicesSettings);
  // In the document, so the dialogs can take and give back the focus.
  document.body.append(fixture.nativeElement);
  return fixture;
}

const NOW = 1_800_000_000_000;
const PHONE = {
  id: "dev-1",
  name: "Pixel",
  public_key: "k",
  paired_at: NOW - 86_400_000,
  allow_approvals: false,
};
const OFFER = {
  offer_id: "pair-1",
  uri: "poimen-pair:v1?relay=wss%3A%2F%2Fr&key=k&id=pair-1&secret=s&expires=1",
  relay_url: "wss://r",
  server_public_key: "pk",
  expires_at: NOW + 5 * 60_000,
};

async function setup(devices: unknown[] = [PHONE], relay: string | null = "wss://r") {
  vi.useFakeTimers({ toFake: ["Date", "setInterval", "clearInterval"] });
  vi.setSystemTime(NOW);
  tauri.reset();
  tauri.answer("get_relay_url", () => relay);
  tauri.answer("device_list", () => ({ server_public_key: "pk", devices }));
  tauri.answer("device_pair_start", () => OFFER);
  const fixture = create();
  const el = fixture.nativeElement as HTMLElement;
  const settle = async () => {
    await fixture.whenStable();
    fixture.detectChanges();
  };
  await vi.waitFor(() => expect(tauri.calls("device_list").length).toBe(1));
  await settle();
  return { fixture, el, settle };
}

const button = (el: ParentNode, selector: string) => el.querySelector<HTMLButtonElement>(selector)!;
/** The button whose text is `name`; `null` when none is shown. */
const named = (el: ParentNode, name: string) =>
  [...el.querySelectorAll<HTMLButtonElement>("button")].find(
    (b) => b.textContent!.trim() === name,
  ) ?? null;
/** The names of the paired phones, as their rows show them. */
const phones = (el: ParentNode) =>
  [...el.querySelectorAll('ul[aria-label="Paired phones"] > li strong')].map((n) => n.textContent);
const qrOf = (el: ParentNode) =>
  el.querySelector('[role="img"][aria-label="QR code of the pairing offer"]');
const pairingOf = (el: ParentNode) => el.querySelector('[role="group"]');
const switchOf = (el: ParentNode) =>
  el.querySelector<HTMLInputElement>('ul[aria-label="Paired phones"] input[type="checkbox"]')!;
/** The text of the polite live region. */
const announced = (el: ParentNode) =>
  el.querySelector('p[aria-live="polite"]')!.textContent!.trim();
const requested = (code = "123456", offerId = "pair-1") =>
  tauri.emit("backend", {
    kind: "device.pair_requested",
    data: { offer_id: offerId, name: "Pixel 9", check_code: code },
  });

describe("devices model", () => {
  it("reads devices and offers and leaves out what lacks an id or a URI", () => {
    expect(parseDeviceList({ devices: [PHONE, { name: "no id" }] })).toEqual([
      {
        id: "dev-1",
        name: "Pixel",
        pairedAt: PHONE.paired_at,
        lastSeen: null,
        allowApprovals: false,
      },
    ]);
    expect(parseOffer(OFFER)).toEqual({
      offerId: "pair-1",
      uri: OFFER.uri,
      expiresAt: OFFER.expires_at,
    });
    expect(parseOffer({ offer_id: "x", uri: "", expires_at: 1 })).toBeNull();
  });

  it("formats the countdown and the check code", () => {
    expect(countdown(300)).toBe("5:00");
    expect(countdown(61)).toBe("1:01");
    expect(countdown(-3)).toBe("0:00");
    expect(groupedCode("123456")).toBe("123 456");
  });

  it("draws a QR code with its finder patterns", () => {
    const qr = qrDrawing(OFFER.uri);
    expect(qr.size).toBeGreaterThanOrEqual(21);
    // The top-left module belongs to a finder pattern, so it is dark.
    expect(qr.path.startsWith("M0 0h1v1h-1z")).toBe(true);
  });
});

describe("DevicesSettings", () => {
  it("disables pairing until a relay URL is set and saves the URL", async () => {
    const { el, settle } = await setup([], null);
    expect(button(el, ".pair").disabled).toBe(true);
    expect(el.textContent).toContain("Set the relay URL first.");
    tauri.answer("set_relay_url", (args) => args?.["url"]);
    const input = el.querySelector<HTMLInputElement>(".relay-url")!;
    input.value = "wss://relay.example";
    input.dispatchEvent(new Event("change"));
    await settle();
    expect(tauri.calls("set_relay_url")).toEqual([{ url: "wss://relay.example" }]);
    expect(button(el, ".pair").disabled).toBe(false);
  });

  it("shows the refusal of a relay URL at the field", async () => {
    const { el, settle } = await setup([], null);
    tauri.answer("set_relay_url", () => {
      throw "The relay URL has a space or a control character.";
    });
    const input = el.querySelector<HTMLInputElement>(".relay-url")!;
    input.value = "wss://a b";
    input.dispatchEvent(new Event("change"));
    await settle();
    expect(el.textContent).toContain("The relay URL has a space");
  });

  it("shows the QR code of the offer and counts down its expiry", async () => {
    const { el, settle } = await setup();
    button(el, ".pair").click();
    await settle();
    expect(tauri.calls("device_pair_start")).toEqual([{ relayUrl: "wss://r" }]);
    const qr = qrOf(el)!;
    expect(qr.getAttribute("aria-label")).toBe("QR code of the pairing offer");
    // Version 5 at level M: 37 modules a side with a quiet zone of 4, 702 of them dark.
    expect(qr.getAttribute("viewBox")).toBe("-4 -4 45 45");
    const d = qr.querySelector("path")!.getAttribute("d")!;
    expect(d.startsWith("M0 0h1v1h-1z")).toBe(true);
    expect(d.match(/M/g)!.length).toBe(702);
    expect(el.textContent).toMatch(/expires in\s+5:00\./);
    // The offer's secret is only in the QR code, never as text.
    expect(el.textContent).not.toContain("secret=");
    // The countdown is not announced.
    expect(announced(el)).toBe("");

    vi.advanceTimersByTime(61_000);
    await settle();
    expect(el.textContent).toMatch(/expires in\s+3:59\./);

    vi.advanceTimersByTime(4 * 60_000);
    await settle();
    expect(qrOf(el)).toBeNull();
    expect(el.textContent).toContain("The code expired");
    expect(announced(el)).toBe("The code expired before a phone used it.");
    // The expired offer and its URI with the secret are gone.
    expect(TestBed.inject(Devices).offer()).toBeNull();
    button(el, ".new-code").click();
    await settle();
    expect(tauri.calls("device_pair_start").length).toBe(2);
  });

  it("offers Confirm only once the phone and its check code arrived", async () => {
    const { el, settle } = await setup();
    button(el, ".pair").click();
    await settle();
    expect(named(el, "Confirm")).toBeNull();
    expect(named(el, "Reject")).toBeNull();

    // An event of another offer (the console pairs too) changes nothing here.
    requested("654321", "pair-other");
    await settle();
    expect(named(el, "Confirm")).toBeNull();

    requested();
    await settle();
    expect(qrOf(el)).toBeNull();
    expect(el.textContent).toContain("Pixel 9");
    expect(el.textContent).toContain("123 456");
    expect(announced(el)).toBe("Pixel 9 wants to pair. Check code 123 456.");
    const added = { ...PHONE, id: "dev-2", name: "Pixel 9" };
    tauri.answer("device_pair_confirm", () => ({ device: added }));
    button(el, ".confirm").click();
    await settle();
    expect(tauri.calls("device_pair_confirm")).toEqual([{ offerId: "pair-1", accept: true }]);
    expect(pairingOf(el)).toBeNull();
    expect(el.textContent).toContain("Pixel 9 is paired.");
    expect(phones(el)).toEqual(["Pixel", "Pixel 9"]);
  });

  it("rejects the phone that waits", async () => {
    const { el, settle } = await setup();
    button(el, ".pair").click();
    await settle();
    requested();
    await settle();
    tauri.answer("device_pair_confirm", () => ({ device: null }));
    button(el, ".reject").click();
    await settle();
    expect(tauri.calls("device_pair_confirm")).toEqual([{ offerId: "pair-1", accept: false }]);
    expect(pairingOf(el)).toBeNull();
    expect(phones(el)).toEqual(["Pixel"]);
  });

  it("shows why a Confirm failed and ends the request, so it cannot be confirmed again", async () => {
    const { el, settle } = await setup();
    button(el, ".pair").click();
    await settle();
    requested();
    await settle();
    tauri.answer("device_pair_confirm", () => {
      throw "conflict: the device key is already paired";
    });
    button(el, ".confirm").click();
    await settle();
    expect(el.querySelector(".pair-error")!.textContent).toContain(
      "Pixel 9 is not paired: conflict: the device key is already paired",
    );
    expect(pairingOf(el)).toBeNull();
    expect(named(el, "Confirm")).toBeNull();
    expect(button(el, ".pair").disabled).toBe(false);
    expect(tauri.calls("device_pair_confirm")).toEqual([{ offerId: "pair-1", accept: true }]);
  });

  it("withdraws the offer on Cancel", async () => {
    const { el, settle } = await setup();
    button(el, ".pair").click();
    await settle();
    button(el, ".cancel-pairing").click();
    await settle();
    expect(qrOf(el)).toBeNull();
    expect(tauri.calls("device_pair_confirm")).toEqual([{ offerId: "pair-1", accept: false }]);
  });

  it("ends the pairing when it was resolved elsewhere and reads the list again", async () => {
    const { el, settle } = await setup();
    button(el, ".pair").click();
    await settle();
    requested();
    await settle();
    tauri.emit("backend", {
      kind: "device.pair_resolved",
      data: { offer_id: "pair-1" },
    });
    await settle();
    expect(pairingOf(el)).toBeNull();
    expect(tauri.calls("device_list").length).toBe(2);
  });

  it("asks before Revoke and removes the row once confirmed", async () => {
    const { el, settle } = await setup();
    tauri.answer("device_revoke", () => ({ revoked: true, closed: 1 }));
    button(el, ".revoke").click();
    await settle();
    expect(el.querySelector("dialog")!.textContent).toContain("Revoke Pixel?");
    expect(tauri.calls("device_revoke")).toEqual([]);

    button(el, "dialog .cancel").click();
    await settle();
    expect(document.querySelector("dialog[open]")).toBeNull();
    expect(phones(el)).toEqual(["Pixel"]);

    button(el, ".revoke").click();
    await settle();
    button(el, ".confirm-revoke").click();
    await settle();
    expect(tauri.calls("device_revoke")).toEqual([{ id: "dev-1" }]);
    expect(document.querySelector("dialog[open]")).toBeNull();
    expect(phones(el)).toEqual([]);
    expect(el.textContent).toContain("No phone is paired.");
  });

  it("keeps the row and shows why when Revoke fails", async () => {
    const { el, settle } = await setup();
    tauri.answer("device_revoke", () => {
      throw "not_found";
    });
    button(el, ".revoke").click();
    await settle();
    button(el, ".confirm-revoke").click();
    await settle();
    expect(el.querySelector("dialog")!.textContent).toContain("not_found");
    expect(phones(el)).toEqual(["Pixel"]);
  });

  it("has the approval switch off for a new phone and asks before it changes", async () => {
    const { el, settle } = await setup();
    const toggle = switchOf(el);
    expect(toggle.checked).toBe(false);

    toggle.click();
    await settle();
    expect(toggle.checked).toBe(false);
    expect(el.querySelector("dialog")!.textContent).toContain("Allow approvals from this phone?");
    button(el, "dialog .cancel").click();
    await settle();
    expect(toggle.checked).toBe(false);
    expect(tauri.calls("device_set")).toEqual([]);

    tauri.answer("device_set", (args) => ({
      ...PHONE,
      allow_approvals: args?.["allowApprovals"],
    }));
    toggle.click();
    await settle();
    button(el, ".confirm-approvals").click();
    await settle();
    expect(tauri.calls("device_set")).toEqual([{ id: "dev-1", allowApprovals: true }]);
    expect(switchOf(el).checked).toBe(true);

    switchOf(el).click();
    await settle();
    expect(el.querySelector("dialog")!.textContent).toContain("Stop approvals from this phone?");
  });

  it("forgets the offer when the page is left, so the QR code is not drawn on return", async () => {
    const { fixture, el, settle } = await setup();
    button(el, ".pair").click();
    await settle();
    expect(qrOf(el)).not.toBeNull();
    fixture.destroy();
    expect(TestBed.inject(Devices).offer()).toBeNull();
    // The server withdraws it too.
    expect(tauri.calls("device_pair_confirm")).toEqual([{ offerId: "pair-1", accept: false }]);

    const again = TestBed.createComponent(DevicesSettings);
    await again.whenStable();
    again.detectChanges();
    expect(qrOf(again.nativeElement as HTMLElement)).toBeNull();
    expect(button(again.nativeElement as HTMLElement, ".pair")).not.toBeNull();
  });

  it("puts the focus on Cancel of Revoke, closes on Escape and gives the focus back", async () => {
    const { el, settle } = await setup();
    const opener = focusOpener();
    button(el, ".revoke").click();
    await settle();
    expectFocusInside(el);
    expect(document.activeElement).toBe(dialogOf(el).querySelector(".cancel"));
    press("Escape");
    await settle();
    expect(el.querySelector("dialog")).toBeNull();
    expect(document.activeElement).toBe(opener);
    expect(tauri.calls("device_revoke")).toEqual([]);
  });

  it("puts the focus into the approval dialog, closes on Escape and gives the focus back", async () => {
    const { el, settle } = await setup();
    const opener = focusOpener();
    switchOf(el).click();
    await settle();
    expectFocusInside(el);
    expect(document.activeElement).toBe(dialogOf(el).querySelector(".cancel"));
    press("Escape");
    await settle();
    expect(el.querySelector("dialog")).toBeNull();
    expect(document.activeElement).toBe(opener);
    expect(switchOf(el).checked).toBe(false);
    expect(tauri.calls("device_set")).toEqual([]);
  });

  it("shows skeleton rows while the list is read", async () => {
    vi.useFakeTimers({ toFake: ["Date", "setTimeout", "clearTimeout"] });
    tauri.reset();
    let answer: (value: unknown) => void = () => undefined;
    tauri.answer("device_list", () => new Promise((resolve) => (answer = resolve)));
    const fixture = create();
    const el = fixture.nativeElement as HTMLElement;
    await vi.waitFor(() => expect(tauri.calls("device_list").length).toBe(1));
    fixture.detectChanges();
    vi.advanceTimersByTime(200);
    fixture.detectChanges();
    const loading = el.querySelector('[role="status"]')!;
    expect(loading.textContent).toContain("Reading the paired phones");
    expect(loading.querySelectorAll("hx-skeleton").length).toBe(2);
    expect(el.textContent).not.toContain("Reading the paired phones…");

    answer({ devices: [PHONE] });
    await fixture.whenStable();
    fixture.detectChanges();
    expect(el.querySelector("hx-skeleton")).toBeNull();
    expect(phones(el)).toEqual(["Pixel"]);
  });

  it("names the failed read and retries it", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    tauri.reset();
    tauri.answer("device_list", () => {
      throw "server not running";
    });
    const fixture = create();
    const el = fixture.nativeElement as HTMLElement;
    await vi.waitFor(() => expect(tauri.calls("device_list").length).toBe(1));
    await fixture.whenStable();
    fixture.detectChanges();
    expect(el.textContent).toContain("could not be read: server not running");
    tauri.answer("device_list", () => ({ devices: [PHONE] }));
    button(el, ".retry").click();
    await fixture.whenStable();
    fixture.detectChanges();
    expect(phones(el)).toEqual(["Pixel"]);
  });
});
