import { describe, expect, it } from "vitest";
import { FakeTauriBridge } from "./fake-tauri-bridge";

describe("fake Tauri bridge", () => {
  it("answers a command from its arguments and records the call", async () => {
    const tauri = new FakeTauriBridge();
    tauri.answer("greet", (args) => `hi ${String(args?.["name"])}`);

    await expect(tauri.invoke("greet", { name: "a" })).resolves.toBe("hi a");
    expect(tauri.calls("greet")).toEqual([{ name: "a" }]);
  });

  it("rejects the call when the answer throws", async () => {
    const tauri = new FakeTauriBridge();
    tauri.answer("save", () => {
      throw new Error("disk full");
    });

    await expect(tauri.invoke("save")).rejects.toThrow("disk full");
    expect(tauri.calls("save")).toEqual([undefined]);
  });

  it("resolves a command without an answer to undefined", async () => {
    const tauri = new FakeTauriBridge();

    await expect(tauri.invoke("unknown")).resolves.toBeUndefined();
    expect(tauri.calls("unknown")).toEqual([undefined]);
  });

  it("emits an event to the listeners of that event only", async () => {
    const tauri = new FakeTauriBridge();
    const seen: string[] = [];
    await tauri.listen<string>("a", (p) => seen.push(`first ${p}`));
    await tauri.listen<string>("a", (p) => seen.push(`second ${p}`));
    await tauri.listen<string>("b", (p) => seen.push(`other ${p}`));

    tauri.emit("a", "x");

    expect(seen).toEqual(["first x", "second x"]);
  });

  it("does not call a stopped listener", async () => {
    const tauri = new FakeTauriBridge();
    const seen: string[] = [];
    const stop = await tauri.listen<string>("a", (p) => seen.push(p));

    stop();
    tauri.emit("a", "x");

    expect(seen).toEqual([]);
  });
});
