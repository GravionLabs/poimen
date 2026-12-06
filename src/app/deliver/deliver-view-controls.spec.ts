// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE } from "../core/ui-state";
import { Deliver } from "./deliver";
import { DeliverView } from "./deliver-view";
import type { DeliverRead } from "./deliver-status";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

beforeEach(() => tauri.reset());

const AT = Date.parse("2026-11-08T12:00:00Z");

async function render() {
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      {
        provide: UI_STORAGE,
        useValue: { getItem: () => null, setItem: () => {} },
      },
    ],
  });
  TestBed.overrideComponent(DeliverView, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/deliver/deliver-view.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(DeliverView);
  const show = async () => {
    await fixture.whenStable();
    fixture.detectChanges();
  };
  await show();
  return {
    el: fixture.nativeElement as HTMLElement,
    deliver: TestBed.inject(Deliver),
    show,
  };
}

describe("run controls on the Runs view (#747)", () => {
  it("offer stop on the running card only for a run that accepts it", async () => {
    const { el, deliver, show } = await render();
    const run = JSON.parse(
      readFileSync("src/app/deliver/fixtures/events-milestone.json", "utf8"),
    ) as Record<string, unknown>;
    const read = (extra: object): DeliverRead => ({
      kind: "events",
      runs: [{ ...run, ...extra }],
    });
    deliver.apply("/r", read({}));
    deliver.now.set(AT);
    await show();
    expect(el.querySelector("[data-testid=stop-after]")).toBeNull();
    deliver.apply("/r", read({ accepts: ["run.stop"] }));
    await show();
    expect(el.querySelector("[data-testid=running] [data-testid=stop-after]")).not.toBeNull();
  });

  it("offer the stop of an older running run of the subject on its own line", async () => {
    const { el, deliver, show } = await render();
    const run = JSON.parse(
      readFileSync("src/app/deliver/fixtures/events-milestone.json", "utf8"),
    ) as Record<string, unknown>;
    const newer = {
      ...run,
      run: "session",
      events: [
        {
          seq: 1,
          ts: "2026-11-08T11:00:00.000Z",
          type: "run.started",
          tone: "neutral",
        },
      ],
    };
    deliver.apply("/r", {
      kind: "events",
      runs: [{ ...run, run: "loop", accepts: ["run.stop"] }, newer],
    });
    deliver.now.set(AT);
    await show();
    expect(el.querySelector("[data-testid=stop-after]")).toBeNull();
    el.querySelector<HTMLElement>("[data-testid=group-toggle]")!.click();
    await show();
    const lines = [...el.querySelectorAll("[data-testid=line]")];
    expect(lines.map((l) => l.querySelector("[data-testid=stop-after]") !== null)).toEqual([
      false,
      true,
    ]);
    expect(el.querySelectorAll("[data-testid=stop-after]").length).toBe(1);
    tauri.answer("deliver_run_command", () => "c1");
    lines[1]!.querySelector<HTMLElement>("[data-testid=stop-after]")!.click();
    await show();
    expect(tauri.invoke).toHaveBeenCalledWith(
      "deliver_run_command",
      expect.objectContaining({ run: "loop" }),
    );
  });

  const milestone = () =>
    JSON.parse(readFileSync("src/app/deliver/fixtures/events-milestone.json", "utf8")) as Record<
      string,
      unknown
    >;
  const started = (hour: string) => [
    {
      seq: 1,
      ts: `2026-11-08T${hour}:00:00.000Z`,
      type: "run.started",
      tone: "neutral",
    },
  ];
  /** Two running runs of one subject; then the newer one, which the card shows, finishes. */
  async function swapCardRun(extra: object, before: (el: HTMLElement) => void) {
    const { el, deliver, show } = await render();
    const older = {
      ...milestone(),
      ...extra,
      run: "older",
      events: started("10"),
    };
    const newer = {
      ...milestone(),
      ...extra,
      run: "newer",
      events: started("11"),
    };
    deliver.apply("/r", { kind: "events", runs: [older, newer] });
    deliver.now.set(AT);
    await show();
    before(el);
    await show();
    const finished = { ...newer, status: "finished", outcome: "succeeded" };
    const swap = async () => {
      deliver.apply("/r", { kind: "events", runs: [older, finished] });
      await show();
    };
    return { el, show, swap };
  }

  it("close an open Stop now confirmation when the card turns to another run", async () => {
    const { el, show, swap } = await swapCardRun({ accepts: ["run.stop"] }, (e) =>
      e.querySelector<HTMLElement>("[data-testid=running] [data-testid=stop-now]")!.click(),
    );
    expect(el.querySelector("[data-testid=stop-confirm]")).not.toBeNull();
    await swap();
    expect(el.querySelector("[data-testid=stop-confirm]")).toBeNull();
    tauri.answer("deliver_run_command", () => "c1");
    el.querySelector<HTMLElement>("[data-testid=running] [data-testid=stop-after]")!.click();
    await show();
    expect(tauri.invoke).toHaveBeenCalledWith(
      "deliver_run_command",
      expect.objectContaining({ run: "older" }),
    );
  });

  it("drop a typed answer when the card turns to another run with the same attention", async () => {
    const answer = (e: HTMLElement) =>
      e.querySelector<HTMLInputElement>("[data-testid=running] [data-testid=answer-text]")!;
    const { el, swap } = await swapCardRun(
      {
        accepts: ["attention.answer"],
        attentions: [{ id: "a1", reason: "needs-decision", needsYou: true }],
      },
      (e) => {
        answer(e).value = "for the newer run";
        answer(e).dispatchEvent(new Event("input"));
      },
    );
    expect(answer(el).value).toBe("for the newer run");
    await swap();
    expect(answer(el).value).toBe("");
  });
});
