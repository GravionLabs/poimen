import { Injector } from "@angular/core";
import { describe, expect, it, vi } from "vitest";
import { HX_UPDATE_BACKEND } from "@gravionlabs/helix-app";
import { QuitGuard } from "./quit-guard";
import { TauriBridge } from "./tauri";
import { errorTitle, poimenUpdateBackend, Updater, type UpdateInfo } from "./updater";

const INFO: UpdateInfo = { version: "0.9.0", currentVersion: "0.8.0", notes: "Notes", date: null };

/** `update_install` finds what `update_check` answers, unless `fresh` says otherwise. */
function setup(
  answers: Record<string, () => unknown>,
  quitGuard?: QuitGuard,
  fresh: () => unknown = () => answers["update_check"]?.(),
) {
  const invoke = vi.fn(async (command: string, args?: { found: (info: unknown) => void }) => {
    if (command === "update_install") args?.found(fresh());
    return answers[command]?.();
  });
  // The channel is the callback itself.
  const bridge = { invoke, channel: <T>(onMessage: T) => onMessage } as unknown as TauriBridge;
  const injector = Injector.create({
    providers: [
      { provide: TauriBridge, useValue: bridge },
      { provide: HX_UPDATE_BACKEND, useValue: poimenUpdateBackend(bridge) },
      { provide: QuitGuard, useValue: quitGuard },
      Updater,
    ],
  });
  return { updater: injector.get(Updater), invoke };
}

describe("Updater", () => {
  it("installs, which restarts the app, only when the unsaved files allow it", async () => {
    const guard = new QuitGuard();
    let allow = false;
    guard.check = async () => allow;
    const { updater, invoke } = setup({ update_check: () => INFO }, guard);
    await updater.check();
    await updater.install();
    expect(invoke).not.toHaveBeenCalledWith("update_install", expect.anything());
    expect(updater.state().kind).toBe("available");
    allow = true;
    await updater.install();
    expect(invoke).toHaveBeenCalledWith("update_install", expect.anything());
  });

  it("makes no call before the user asks", () => {
    const { updater, invoke } = setup({});
    expect(updater.state().kind).toBe("idle");
    expect(invoke).not.toHaveBeenCalled();
  });

  it("offers a newer version with its notes", async () => {
    const { updater } = setup({ update_check: () => INFO });
    await updater.check();
    expect(updater.state()).toEqual({ kind: "available", info: INFO });
  });

  it("says when it is up to date", async () => {
    const { updater } = setup({ update_check: () => null });
    await updater.check();
    expect(updater.state().kind).toBe("current");
  });

  it("names a failed check", async () => {
    const { updater } = setup({
      update_check: () => {
        throw "offline";
      },
    });
    await updater.check();
    expect(updater.state()).toEqual({
      kind: "error",
      step: "check",
      message: "offline",
      info: null,
    });
    expect(errorTitle("check")).toBe("Update check failed");
  });

  it("keeps the update available after a failed install and retries it", async () => {
    let fail = true;
    const { updater, invoke } = setup({
      update_check: () => INFO,
      update_install: () => {
        if (fail) throw new Error("signature mismatch");
      },
    });
    await updater.check();
    await updater.install();
    expect(updater.state()).toEqual({
      kind: "error",
      step: "install",
      message: "signature mismatch",
      info: INFO,
    });
    expect(errorTitle("install")).toBe("Update failed");
    fail = false;
    await updater.install();
    expect(updater.state().kind).toBe("installing");
    expect(invoke.mock.calls.filter(([c]) => c === "update_install")).toHaveLength(2);
  });

  it("shows the newer version the install finds, also when its download fails", async () => {
    const newer: UpdateInfo = { ...INFO, version: "0.10.0", notes: "Newer" };
    let fail = true;
    let during: unknown;
    const { updater } = setup(
      {
        update_check: () => INFO,
        update_install: () => {
          during = updater.state();
          if (fail) throw "HTTP 404";
        },
      },
      undefined,
      () => newer,
    );
    await updater.check();
    await updater.install();
    expect(updater.state()).toEqual({
      kind: "error",
      step: "install",
      message: "HTTP 404",
      info: newer,
    });

    fail = false;
    await updater.install();
    expect(during).toEqual({ kind: "installing", info: newer });
  });

  it("says it is up to date when the install finds no update", async () => {
    const { updater } = setup({ update_check: () => INFO }, undefined, () => null);
    await updater.check();
    await updater.install();
    expect(updater.state()).toEqual({ kind: "current" });
  });

  it("does not install without a found update", async () => {
    const { updater, invoke } = setup({});
    await updater.install();
    expect(invoke).not.toHaveBeenCalled();
  });

  it("backend: relaunch is a no-op because update_install restarts", async () => {
    const calls: string[] = [];
    const invoke = async (command: string) => {
      calls.push(command);
      return null;
    };
    const backend = poimenUpdateBackend({
      invoke,
      channel: () => null,
    } as unknown as TauriBridge);
    await backend.relaunch();
    expect(calls).toEqual([]);
    await backend.check();
    await backend.install();
    expect(calls).toEqual(["update_check", "update_install"]);
  });
});
