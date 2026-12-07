import { describe, expect, it } from "vitest";
import {
  dropAction,
  imagePasteRefusal,
  overRect,
  pastedImageType,
  quotePaths,
  quotePosix,
  quotePowerShell,
  savableImage,
} from "./drop";

describe("quoting", () => {
  it("quotes spaces and unicode in single quotes", () => {
    expect(quotePaths(["/a b/c", "/tmp/Ünï cödé 🎉.txt"], false)).toBe(
      "'/a b/c' '/tmp/Ünï cödé 🎉.txt'",
    );
  });
  it("escapes a single quote for POSIX and doubles it for PowerShell", () => {
    expect(quotePosix("/it's")).toBe(`'/it'\\''s'`);
    expect(quotePowerShell("C:\\it's")).toBe("'C:\\it''s'");
    expect(quotePaths(["C:\\a b"], true)).toBe("'C:\\a b'");
  });
  it("leaves shell metacharacters inert", () => {
    expect(quotePosix("/a$(x);`y`")).toBe("'/a$(x);`y`'");
  });
});

describe("overRect", () => {
  const rect = { left: 10, top: 20, right: 110, bottom: 120 };
  it("scales physical pixels to CSS pixels", () => {
    expect(overRect({ x: 40, y: 80 }, rect, 2)).toBe(true);
    expect(overRect({ x: 10, y: 80 }, rect, 2)).toBe(false);
    expect(overRect({ x: 220, y: 80 }, rect, 2)).toBe(false);
    expect(overRect({ x: 40, y: 240 }, rect, 2)).toBe(false);
  });
});

describe("dropAction", () => {
  const box = { machine: "box", tooOld: false };
  const ok = { remote: null, control: true, windows: false };
  it("types the quoted paths in control mode", () => {
    expect(dropAction(["/a b"], ok)).toEqual({ kind: "type", text: "'/a b'" });
  });
  it("sends the files of a remote pane to its machine", () => {
    expect(dropAction(["/a"], { ...ok, remote: box })).toEqual({
      kind: "send",
      machine: "box",
    });
  });
  it("refuses on a remote pane in observer mode", () => {
    expect(dropAction(["/a"], { ...ok, remote: box, control: false })).toMatchObject({
      kind: "refuse",
      notice: expect.stringContaining("read-only"),
    });
  });
  it("refuses on a machine with a server that is too old, with an update hint", () => {
    const remote = { ...box, tooOld: true };
    expect(dropAction(["/a"], { ...ok, remote, control: false })).toEqual({
      kind: "refuse",
      notice:
        "Dropped files are local paths and do not exist on a remote machine. " +
        "Update poimen-server on box (Settings, Machines) to send files there.",
    });
  });
  it("refuses in observer mode", () => {
    expect(dropAction(["/a"], { ...ok, control: false })).toMatchObject({
      kind: "refuse",
    });
  });
  it("ignores an empty drop", () => {
    expect(dropAction([], ok)).toBeNull();
  });
});

describe("image paste helpers (#906)", () => {
  it("finds the image of a paste without text", () => {
    expect(pastedImageType(["image/png"])).toBe("image/png");
    expect(pastedImageType(["text/plain", "image/png"])).toBeNull();
    expect(pastedImageType(["text/html"])).toBeNull();
  });
  it("refuses read-only and a machine with a server that is too old", () => {
    const remote = { machine: "box", tooOld: false };
    expect(imagePasteRefusal({ remote: { ...remote, tooOld: true }, control: true })).toContain(
      "Update poimen-server on box",
    );
    expect(imagePasteRefusal({ remote, control: false })).toContain("read-only");
    expect(imagePasteRefusal({ remote, control: true })).toBeNull();
    expect(imagePasteRefusal({ remote: null, control: false })).toContain("read-only");
    expect(imagePasteRefusal({ remote: null, control: true })).toBeNull();
  });
  it("saves only the four types", () => {
    expect(savableImage("image/webp")).toBe(true);
    expect(savableImage("image/svg+xml")).toBe(false);
  });
});
