// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { NewSpaces, type SpaceRepo } from "../core/new-space";
import { expectFocusInside, focusOpener, press } from "../ui/dialog-shell/dialog-contract";
import { WorktreeDialog } from "./worktree-dialog";

const worktree = signal<SpaceRepo | null>(null);
const create = {
  worktree,
  error: signal<string | null>(null),
  busy: signal(false),
  createWorktree: vi.fn(async () => undefined),
  cancel: vi.fn(() => worktree.set(null)),
};

async function setup() {
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({ providers: [{ provide: NewSpaces, useValue: create }] });
  TestBed.overrideComponent(WorktreeDialog, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/space-dialog/worktree-dialog.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(WorktreeDialog);
  const root = fixture.nativeElement as HTMLElement;
  const settle = async () => {
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
  };
  const field = (name: string) => root.querySelector<HTMLInputElement>(`input[name=${name}]`)!;
  const type = async (name: string, value: string) => {
    field(name).value = value;
    field(name).dispatchEvent(new Event("input"));
    await settle();
  };
  const confirm = () => root.querySelector<HTMLButtonElement>(".confirm")!;
  return { root, settle, field, type, confirm };
}

describe("WorktreeDialog", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  beforeEach(() => {
    vi.clearAllMocks();
    worktree.set(null);
    create.error.set(null);
  });

  it("starts with the space's branch as base and submits both fields", async () => {
    const { root, settle, field, type, confirm } = await setup();
    await settle();
    expect(root.querySelector("form")).toBeNull();
    worktree.set({ dir: "/work/app", branch: "dev" });
    await settle();
    expect(field("branch").value).toBe("");
    expect(field("base").value).toBe("dev");
    expect(confirm().disabled).toBe(true);
    await type("branch", "feat/x");
    expect(confirm().disabled).toBe(false);
    root.querySelector("form")!.dispatchEvent(new Event("submit"));
    expect(create.createWorktree).toHaveBeenCalledWith("feat/x", "dev");
  });

  it("starts over when opened again, and shows the error", async () => {
    const { root, settle, field, type } = await setup();
    worktree.set({ dir: "/a", branch: "main" });
    await settle();
    await type("branch", "old");
    await type("base", "other");
    worktree.set({ dir: "/b", branch: "next" });
    create.error.set("bad name");
    await settle();
    expect(field("branch").value).toBe("");
    expect(field("base").value).toBe("next");
    expect(root.textContent).toContain("bad name");
  });

  it("the branch field takes the focus, Escape cancels, the focus goes back", async () => {
    const opener = focusOpener();
    const { root, settle, field } = await setup();
    document.body.appendChild(root);
    worktree.set({ dir: "/a", branch: "main" });
    await settle();
    expectFocusInside(root);
    expect(document.activeElement).toBe(field("branch"));
    press("Escape");
    await settle();
    expect(create.cancel).toHaveBeenCalled();
    expect(root.querySelector("form")).toBeNull();
    expect(document.activeElement).toBe(opener);
    opener.remove();
    root.remove();
  });
});
