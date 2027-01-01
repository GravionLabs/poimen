// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { By } from "@angular/platform-browser";
import { Bridge, PairOutcome, PairStarted } from "../bridge";
import { PairingView } from "./pairing-view";

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});
afterEach(() => {
  TestBed.resetTestingModule();
  vi.useRealTimers();
});

const URI = "poimen-pair:v1?relay=wss%3A%2F%2Frelay.example&id=pair-1";
const STARTED: PairStarted = {
  offerId: "pair-1",
  machineId: "66687aad",
  checkCode: "042917",
  expiresAt: 1,
};

/** A promise the test settles. */
function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function setup() {
  const wait = deferred<PairOutcome>();
  const bridge = {
    pairStart: vi.fn((_uri: string, _name: string) => Promise.resolve(STARTED)),
    pairWait: vi.fn((_offerId: string) => wait.promise),
    pairCancel: vi.fn((_uri: string) => Promise.resolve()),
    scanQrCode: vi.fn(() => Promise.resolve(URI)),
  };
  TestBed.configureTestingModule({ providers: [{ provide: Bridge, useValue: bridge }] });
  const fixture = TestBed.createComponent(PairingView);
  const closed = vi.fn();
  fixture.componentInstance.closed.subscribe(closed);
  fixture.detectChanges();
  const el = fixture.nativeElement as HTMLElement;
  /** Lets the pending promises run, then renders. */
  const settle = async () => {
    await fixture.whenStable();
    fixture.detectChanges();
  };
  return { fixture, el, bridge, wait, closed, settle };
}

function paste(el: HTMLElement, text: string) {
  const area = el.querySelector<HTMLTextAreaElement>("textarea.uri")!;
  area.value = text;
  area.dispatchEvent(new Event("input"));
}

const button = (el: HTMLElement, cls: string) => el.querySelector<HTMLButtonElement>(`.${cls}`)!;

describe("PairingView", () => {
  /** The two ways back: the button of the top bar and the `back` output of the shell. */
  const BACK = {
    button: ({ el }: ReturnType<typeof setup>) =>
      el.querySelector<HTMLButtonElement>('header button[aria-label="Back"]')!.click(),
    output: ({ fixture }: ReturnType<typeof setup>) => {
      const shell = fixture.debugElement.query(By.css("hx-mobile-shell"));
      expect(shell.componentInstance.edgeSwipe()).toBe(true);
      shell.triggerEventHandler("back");
    },
  };

  describe.each(Object.entries(BACK))("back by %s", (_name, back) => {
    it("only closes the view before a pairing started", () => {
      const view = setup();
      back(view);
      expect(view.closed).toHaveBeenCalledOnce();
      expect(view.bridge.pairCancel).not.toHaveBeenCalled();
    });

    it("cancels the pairing while it connects or waits", async () => {
      for (const connecting of [true, false]) {
        const view = setup();
        if (connecting) view.bridge.pairStart.mockReturnValueOnce(deferred<PairStarted>().promise);
        paste(view.el, URI);
        await view.settle();
        button(view.el, "pair").click();
        await view.settle();
        back(view);
        expect(view.closed).toHaveBeenCalledOnce();
        expect(view.bridge.pairCancel.mock.calls).toEqual([[URI]]);
        TestBed.resetTestingModule();
      }
    });

    it("only closes the view once refused, and after a confirmation as Done does", async () => {
      for (const outcome of ["refused", "confirmed"] as const) {
        const view = setup();
        paste(view.el, URI);
        await view.settle();
        button(view.el, "pair").click();
        await view.settle();
        view.wait.resolve(outcome);
        await view.settle();
        back(view);
        expect(view.closed).toHaveBeenCalledOnce();
        expect(view.bridge.pairCancel).not.toHaveBeenCalled();
        TestBed.resetTestingModule();
      }
    });
  });

  it("pairs with a pasted link and shows the check code while it waits", async () => {
    const { el, bridge, settle } = setup();
    paste(el, `  ${URI}\n`);
    await settle();
    button(el, "pair").click();
    await settle();

    expect(bridge.pairStart).toHaveBeenCalledWith(URI, "My phone");
    expect(bridge.pairWait).toHaveBeenCalledWith("pair-1");
    expect(el.querySelector(".code")?.textContent).toBe("042917");
    expect(el.textContent).toContain("Waiting for the confirmation on the machine");
  });

  it("pairs with a scanned code", async () => {
    const { el, bridge, settle } = setup();
    button(el, "scan").click();
    await settle();

    expect(bridge.scanQrCode).toHaveBeenCalled();
    expect(bridge.pairStart).toHaveBeenCalledWith(URI, "My phone");
    expect(el.querySelector(".code")?.textContent).toBe("042917");
  });

  it("says why a scan failed and does not pair", async () => {
    const { el, bridge, settle } = setup();
    bridge.scanQrCode.mockRejectedValueOnce("camera unavailable");
    button(el, "scan").click();
    await settle();

    expect(bridge.pairStart).not.toHaveBeenCalled();
    expect(el.querySelector(".error")?.textContent).toContain(
      "The code could not be scanned: camera unavailable",
    );
  });

  it("shows that the pairing is done once the machine confirmed", async () => {
    const { el, wait, closed, settle } = setup();
    paste(el, URI);
    await settle();
    button(el, "pair").click();
    await settle();
    wait.resolve("confirmed");
    await settle();

    expect(el.querySelector(".paired")?.textContent).toContain("Paired with the machine.");
    button(el, "done").click();
    expect(closed).toHaveBeenCalledOnce();
  });

  it("shows a refused pairing and starts over with Try again", async () => {
    const { el, wait, settle } = setup();
    paste(el, URI);
    await settle();
    button(el, "pair").click();
    await settle();
    wait.resolve("refused");
    await settle();

    expect(el.querySelector(".refused")?.textContent).toContain(
      "The machine did not confirm the pairing in time, or it was refused there.",
    );
    button(el, "again").click();
    await settle();
    expect(el.querySelector<HTMLTextAreaElement>("textarea.uri")?.value).toBe("");
    expect(el.querySelector(".code")).toBeNull();
  });

  it("goes back to the link with the reason when the handshake fails", async () => {
    const { el, bridge, settle } = setup();
    bridge.pairStart.mockRejectedValueOnce(
      "the pairing code has expired; show a new one on the machine",
    );
    paste(el, URI);
    await settle();
    button(el, "pair").click();
    await settle();

    expect(bridge.pairWait).not.toHaveBeenCalled();
    expect(el.querySelector(".error")?.textContent).toContain("the pairing code has expired");
    expect(el.querySelector<HTMLTextAreaElement>("textarea.uri")?.value).toBe(URI);
  });

  it("leaves with Cancel while it connects and ignores the late answer of the machine", async () => {
    const { el, bridge, closed, settle } = setup();
    const start = deferred<PairStarted>();
    bridge.pairStart.mockReturnValueOnce(start.promise);
    paste(el, `${URI}\n`);
    await settle();
    button(el, "pair").click();
    await settle();
    expect(el.textContent).toContain("Connecting to the machine");
    button(el, "cancel").click();
    expect(closed).toHaveBeenCalledOnce();
    expect(bridge.pairCancel.mock.calls).toEqual([[URI]]);

    start.resolve(STARTED);
    await settle();
    expect(bridge.pairWait).not.toHaveBeenCalled();
    expect(el.querySelector(".code")).toBeNull();
    // The core may have got the first cancel before the pairing.
    expect(bridge.pairCancel.mock.calls).toEqual([[URI], [URI]]);
  });

  it("leaves with Cancel while it waits and ignores a later confirmation", async () => {
    const { el, bridge, wait, closed, settle } = setup();
    paste(el, URI);
    await settle();
    button(el, "pair").click();
    await settle();
    button(el, "cancel").click();
    expect(closed).toHaveBeenCalledOnce();
    expect(bridge.pairCancel.mock.calls).toEqual([[URI]]);

    wait.resolve("confirmed");
    await settle();
    expect(el.querySelector(".paired")).toBeNull();
    expect(closed).toHaveBeenCalledOnce();
  });

  it("does not pair with a code scanned after Cancel", async () => {
    const { el, bridge, closed, settle } = setup();
    const scan = deferred<string>();
    bridge.scanQrCode.mockReturnValueOnce(scan.promise);
    button(el, "scan").click();
    const cancel = [...el.querySelectorAll("button")].find(
      (b) => b.textContent?.trim() === "Cancel",
    )!;
    cancel.click();
    expect(closed).toHaveBeenCalledOnce();
    scan.resolve(URI);
    await settle();
    expect(bridge.pairStart).not.toHaveBeenCalled();
  });

  it("counts down the time until the offer ends while it waits", async () => {
    vi.useFakeTimers({ toFake: ["Date", "setInterval", "clearInterval"], now: 1_000_000 });
    const { el, bridge, wait, settle } = setup();
    bridge.pairStart.mockResolvedValueOnce({ ...STARTED, expiresAt: 1_062_000 });
    const left = () => el.querySelector(".left")?.textContent;
    paste(el, URI);
    await settle();
    // The user takes a while: the countdown starts from the time of the check code.
    vi.setSystemTime(1_001_000);
    button(el, "pair").click();
    await settle();
    expect(left()).toBe("The pairing code ends in 1:01");
    vi.advanceTimersByTime(2000);
    await settle();
    expect(left()).toBe("The pairing code ends in 0:59");
    vi.advanceTimersByTime(70_000);
    await settle();
    expect(left()).toBe("The pairing code ends in 0:00");

    wait.resolve("refused");
    await settle();
    expect(vi.getTimerCount()).toBe(0);
  });

  it("offers Pair only with a link and a name", async () => {
    const { el, settle } = setup();
    expect(button(el, "pair").disabled).toBe(true);
    paste(el, URI);
    await settle();
    expect(button(el, "pair").disabled).toBe(false);
    const name = el.querySelector<HTMLInputElement>("input.name")!;
    name.value = "  ";
    name.dispatchEvent(new Event("input"));
    await settle();
    expect(button(el, "pair").disabled).toBe(true);
  });
});
