import { Injector } from "@angular/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { StartGate, programOf } from "./start-gate";
import { TauriBridge } from "./tauri";
import { tauri } from "./tauri.mock";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("./tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./tauri.mock")).tauri.listen,
}));

describe("StartGate (#1804)", () => {
  let gate: StartGate;

  beforeEach(() => {
    tauri.reset();
    gate = Injector.create({ providers: [TauriBridge, StartGate] }).get(StartGate);
  });

  it("goes on without a question when the account is open or the command fails", async () => {
    tauri.answer("limits_start_gate", () => null);
    expect(await gate.confirm([{ program: "claude" }])).toBe(true);
    tauri.answer("limits_start_gate", () => {
      throw new Error("offline");
    });
    expect(await gate.confirm([{ program: "claude", machine: "box" }])).toBe(true);
    expect(gate.current()).toBeNull();
  });

  it("asks once with each reason once, and answers with the user's choice", async () => {
    tauri.answer("limits_start_gate", (args) => `${String(args?.["program"])} at 90 %`);
    const done = gate.confirm([
      { program: "claude" },
      { program: "claude" },
      { program: "copilot" },
    ]);
    await vi.waitFor(() => expect(gate.current()).not.toBeNull());
    expect(gate.current()!.reasons).toEqual(["claude at 90 %", "copilot at 90 %"]);
    gate.current()!.answer(true);
    expect(await done).toBe(true);
    expect(gate.current()).toBeNull();
  });

  it("sends the arguments for opencode only, whose account is its model's provider", async () => {
    tauri.answer("limits_start_gate", () => null);
    await gate.confirm([
      { program: "claude", args: ["one"] },
      { program: "claude", args: ["two"] },
      { program: "/opt/bin/opencode", args: ["--model", "anthropic/x"] },
    ]);
    expect(tauri.calls("limits_start_gate")).toEqual([
      { program: "claude", account: null, machine: null },
      {
        program: "/opt/bin/opencode",
        args: ["--model", "anthropic/x"],
        account: null,
        machine: null,
      },
    ]);
  });

  it("reads the program of a command line", () => {
    expect(programOf("claude 'implement #1'")).toBe("claude");
    expect(programOf("'/opt/my tools/claude' --model x")).toBe("/opt/my tools/claude");
    expect(programOf('"claude" x')).toBe("claude");
    expect(programOf("")).toBe("");
  });
});
