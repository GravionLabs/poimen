// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { Attention } from "../core/attention";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE, type UiStorage } from "../core/ui-state";
import {
  dialogOf,
  expectFocusInside,
  focusOpener,
  press,
} from "../ui/dialog-shell/dialog-contract";
import { Changes, operationLabel, type ChangeList, type ChangeOperation } from "./changes";
import { ChangesView } from "./changes-view";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});
beforeEach(() => tauri.reset());
afterEach(() => TestBed.resetTestingModule());

const REBASE: ChangeOperation = { kind: "rebase", step: 3, total: 7, conflicts: true };

function list(operation: ChangeOperation | null): ChangeList {
  return { base: "HEAD", scope: "uncommitted", from: "HEAD", files: [], operation };
}

describe("operationLabel", () => {
  it("names the operation and the rebase step", () => {
    expect(operationLabel(REBASE)).toBe("Rebase in progress (3/7)");
    expect(operationLabel({ kind: "merge", step: null, total: null, conflicts: false })).toBe(
      "Merge in progress",
    );
    expect(operationLabel({ kind: "cherry_pick", step: null, total: null, conflicts: false })).toBe(
      "Cherry-pick in progress",
    );
  });
});

async function open(operation: ChangeOperation | null) {
  tauri.answer("changes_list", () => list(operation));
  const storage = { getItem: () => null, setItem: () => undefined } as unknown as UiStorage;
  TestBed.configureTestingModule({
    providers: [
      { provide: UI_STORAGE, useValue: storage },
      { provide: SpacesStore, useValue: { panes: signal(new Map()) } },
      { provide: Attention, useValue: new Attention() },
    ],
  });
  const f = TestBed.createComponent(ChangesView);
  f.componentRef.setInput("dir", "/repo");
  const changes = f.debugElement.injector.get(Changes);
  for (let i = 0; i < 50 && !changes.list(); i++) {
    await f.whenStable();
    f.detectChanges();
  }
  f.detectChanges();
  const el = f.nativeElement as HTMLElement;
  return { f, el, changes, q: (s: string) => el.querySelector<HTMLButtonElement>(s) };
}

describe("the operation banner", () => {
  it("is absent without an operation", async () => {
    const { el } = await open(null);
    expect(el.querySelector(".operation")).toBeNull();
  });

  it("shows the label, Abort, and a disabled Continue while conflicts are left", async () => {
    const { el, q } = await open(REBASE);
    expect(el.querySelector(".operation")?.textContent).toContain("Rebase in progress (3/7)");
    expect(q(".abort-operation")).not.toBeNull();
    expect(q(".continue-operation")?.disabled).toBe(true);
  });

  it("refuses push in the view while an operation is in progress", async () => {
    const { f, q, changes } = await open(REBASE);
    await changes.setScope("uncommitted");
    await f.whenStable();
    f.detectChanges();
    expect(q(".push")).not.toBeNull();
    expect(q(".push")!.disabled).toBe(true);
  });

  it("continues when no conflict is left", async () => {
    tauri.answer("changes_continue_operation", () => "");
    const { f, q } = await open({ ...REBASE, conflicts: false });
    expect(q(".continue-operation")?.disabled).toBe(false);
    q(".continue-operation")!.click();
    await f.whenStable();
    expect(tauri.calls("changes_continue_operation")).toEqual([{ dir: "/repo" }]);
  });

  it("aborts only after the confirmation", async () => {
    tauri.answer("changes_abort_operation", () => "");
    const { f, el, q } = await open(REBASE);
    q(".abort-operation")!.click();
    f.detectChanges();
    expect(tauri.calls("changes_abort_operation")).toEqual([]);
    expect(el.querySelector("app-dialog-shell")).not.toBeNull();
    q(".confirm-abort")!.click();
    await f.whenStable();
    expect(tauri.calls("changes_abort_operation")).toEqual([{ dir: "/repo" }]);
  });

  it("does not abort when the dialog is cancelled", async () => {
    const { f, el, q } = await open(REBASE);
    q(".abort-operation")!.click();
    f.detectChanges();
    el.querySelector<HTMLButtonElement>("app-dialog-shell .cancel")!.click();
    f.detectChanges();
    expect(el.querySelector("app-dialog-shell")).toBeNull();
    expect(tauri.calls("changes_abort_operation")).toEqual([]);
  });

  it("keeps the dialog keyboard contract: focus on Cancel, Escape closes, focus returns", async () => {
    const { f, el, q } = await open(REBASE);
    document.body.append(el);
    const opener = focusOpener();
    q(".abort-operation")!.click();
    f.detectChanges();
    await f.whenStable();
    f.detectChanges();
    expectFocusInside(el);
    expect(document.activeElement).toBe(dialogOf(el).querySelector(".cancel"));
    press("Escape");
    await f.whenStable();
    f.detectChanges();
    expect(el.querySelector("app-dialog-shell")).toBeNull();
    expect(tauri.calls("changes_abort_operation")).toEqual([]);
    expect(document.activeElement).toBe(opener);
  });
});
