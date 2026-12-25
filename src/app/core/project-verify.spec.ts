import { Injector } from "@angular/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { lastToast, testMessages } from "../../testing/toasts";
import { ProjectVerify } from "./project-verify";
import { SpaceActions } from "./space-actions";
import { SpacesStore } from "./spaces-store";
import { TauriBridge } from "./tauri";
import { tauri } from "./tauri.mock";
import { UI_STORAGE, UiState } from "./ui-state";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("./tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./tauri.mock")).tauri.listen,
}));

describe("ProjectVerify", () => {
  let injector: Injector;
  let verify: ProjectVerify;

  beforeEach(() => {
    tauri.reset();
    tauri.answer("snapshot", () => ({
      spaces: [],
      tabs: [],
      terminals: [{ terminal_id: "t2", tab_id: "tab2" }],
    }));
    injector = Injector.create({
      providers: [
        testMessages(),
        { provide: UI_STORAGE, useValue: null },
        TauriBridge,
        SpacesStore,
        UiState,
        SpaceActions,
        ProjectVerify,
      ],
    });
    verify = injector.get(ProjectVerify);
  });

  it("asks for the pane and resolves to the started verify pane", async () => {
    tauri.answer("pane_verify", () => ({ state: "started", terminal: "t2" }));
    const pane = await verify.run("t1");
    expect(tauri.calls("pane_verify")).toEqual([{ terminalId: "t1" }]);
    expect(pane?.terminal_id).toBe("t2");
    expect(lastToast(injector)).toBeUndefined();
  });

  it.each([
    ["none", "This project has no verify command."],
    [
      "untrusted",
      "The project file is not trusted, so the verify did not run. Create a space for the project to review and trust its commands.",
    ],
    [
      "sandboxed",
      "The verify did not run, because a sandboxed agent could change the files it uses.",
    ],
    ["running", "A verify of this pane is already running."],
  ])("says why nothing ran for %s", async (state, message) => {
    tauri.answer("pane_verify", () => ({ state }));
    expect(await verify.run("t1")).toBeUndefined();
    expect(lastToast(injector)).toBe(message);
  });

  it("names a server that does not know the request", async () => {
    tauri.answer("pane_verify", () => {
      throw "unknown_method";
    });
    expect(await verify.run("t1")).toBeUndefined();
    expect(lastToast(injector)).toBe(
      "The server of this pane does not know the verify yet. Update it.",
    );
  });

  it("shows any other error", async () => {
    tauri.answer("pane_verify", () => {
      throw "no host";
    });
    await verify.run("t1");
    expect(lastToast(injector)).toBe("Project: Verify failed: no host");
  });

  it("without an active pane says so and asks nothing", async () => {
    expect(await verify.run(undefined)).toBeUndefined();
    expect(tauri.calls("pane_verify")).toEqual([]);
    expect(lastToast(injector)).toContain("no active pane");
  });
});
