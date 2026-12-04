import { describe, expect, it } from "vitest";
import {
  missingPinned,
  parsePinnedScripts,
  pinKey,
  scriptRoot,
  withPinned,
  withoutPinned,
} from "./pinned-scripts-model";
import { parseSettings } from "./settings";

describe("pinned scripts model", () => {
  it("takes the repository root from the project script directory", () => {
    expect(scriptRoot("/work/app/.agents/scripts")).toBe("/work/app");
    expect(scriptRoot("C:\\src\\app\\.agents\\scripts")).toBe("C:\\src\\app");
    expect(scriptRoot("/elsewhere")).toBeNull();
    expect(scriptRoot(null)).toBeNull();
  });

  it("keys the pins of a machine's repository by machine and root (#1097)", () => {
    expect(pinKey("box", "/srv/app/.agents/scripts")).toBe("box::/srv/app");
    expect(pinKey(null, "/srv/app/.agents/scripts")).toBe("/srv/app");
    expect(pinKey("box", null)).toBeNull();
  });

  it("reads pinnedScripts of the settings and drops invalid entries", () => {
    expect(parsePinnedScripts({ "/a": ["x", "y", "x", 3, ""], "/b": "z", "/c": [] })).toEqual({
      "/a": ["x", "y"],
    });
    expect(parsePinnedScripts([])).toEqual({});
    expect(parseSettings({ pinnedScripts: { "/a": ["x"] } }).pinnedScripts).toEqual({
      "/a": ["x"],
    });
    expect(parseSettings({}).pinnedScripts).toEqual({});
  });

  it("appends a pin once and keeps the order", () => {
    const one = withPinned({}, "/a", "x");
    expect(withPinned(one, "/a", "y")).toEqual({ "/a": ["x", "y"] });
    expect(withPinned(one, "/a", "x")).toBe(one);
  });

  it("removes a pin and drops an empty root", () => {
    expect(withoutPinned({ "/a": ["x", "y"], "/b": ["z"] }, "/a", "x")).toEqual({
      "/a": ["y"],
      "/b": ["z"],
    });
    expect(withoutPinned({ "/a": ["x"] }, "/a", "x")).toEqual({});
  });

  it("names the pins without a script", () => {
    expect(missingPinned(["a", "b", "c"], ["c", "a"])).toEqual(["b"]);
  });
});
