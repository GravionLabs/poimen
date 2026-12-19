import { describe, expect, it } from "vitest";
import {
  DEFAULT_SHORTCUTS,
  ariaShortcut,
  formatShortcut,
  isViewChordKeptFromTerminal,
  shortcutKeys,
  matchShortcut,
  matchesAccelerator,
  parseChord,
  parseShortcuts,
} from "./shortcuts";

const key = (k: string, extra: Partial<KeyboardEvent> = {}) => ({
  key: k,
  code: "",
  metaKey: false,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  ...extra,
});
const mac = { mac: true, inTerminal: false };
const other = { mac: false, inTerminal: false };

describe("parseShortcuts", () => {
  it("keeps the defaults for anything but strings", () => {
    expect(parseShortcuts(null)).toEqual(DEFAULT_SHORTCUTS);
    expect(parseShortcuts({ closeTab: 1, refresh: "Ctrl+F5" }).closeTab).toBe("CmdOrCtrl+W");
    expect(parseShortcuts({ refresh: "Ctrl+F5" }).refresh).toBe("Ctrl+F5");
    expect(parseShortcuts({ refresh: "" }).refresh).toBe("");
  });
});

describe("parseChord", () => {
  it("resolves CmdOrCtrl per platform", () => {
    expect(parseChord("CmdOrCtrl+Shift+W", true)).toMatchObject({
      meta: true,
      ctrl: false,
    });
    expect(parseChord("CmdOrCtrl+Shift+W", false)).toMatchObject({
      meta: false,
      ctrl: true,
    });
  });

  it("is null for an unbound or unreadable shortcut", () => {
    expect(parseChord("", false)).toBeNull();
    expect(parseChord("Hyper+W", false)).toBeNull();
  });
});

describe("matchShortcut", () => {
  it("matches the defaults with Ctrl outside macOS", () => {
    expect(matchShortcut(key("b", { ctrlKey: true }), DEFAULT_SHORTCUTS, other)).toBe(
      "toggleSidebar",
    );
    expect(
      matchShortcut(
        key("|", { ctrlKey: true, shiftKey: true, code: "Backslash" }),
        DEFAULT_SHORTCUTS,
        other,
      ),
    ).toBe("splitDown");
    expect(
      matchShortcut(key("ArrowRight", { ctrlKey: true, altKey: true }), DEFAULT_SHORTCUTS, other),
    ).toBe("nextTab");
  });

  it("leaves quick open to the pane editor, which matches it also with Cmd (#1403)", () => {
    const ctrl = key("p", { ctrlKey: true });
    expect(matchShortcut(ctrl, DEFAULT_SHORTCUTS, other)).toBeNull();
    expect(matchesAccelerator(ctrl, DEFAULT_SHORTCUTS.quickOpen, false)).toBe(true);
    const cmd = key("p", { metaKey: true });
    expect(matchesAccelerator(cmd, DEFAULT_SHORTCUTS.quickOpen, true)).toBe(true);
    expect(matchesAccelerator(cmd, "", true)).toBe(false);
  });

  it("binds find, replace and go to line for the editors without a collision (#1339)", () => {
    const { findInFile, replaceInFile, goToLine, find } = DEFAULT_SHORTCUTS;
    expect([findInFile, replaceInFile, goToLine]).toEqual([
      "CmdOrCtrl+F",
      "CmdOrCtrl+Alt+F",
      "CmdOrCtrl+G",
    ]);
    expect(find).toBe("CmdOrCtrl+Shift+F");
    const values = Object.values(DEFAULT_SHORTCUTS).filter((v) => v !== "");
    expect(new Set(values).size).toBe(values.length);
    // View actions: the window leaves them to the editor, on Ctrl and on Cmd.
    expect(matchShortcut(key("f", { ctrlKey: true }), DEFAULT_SHORTCUTS, other)).toBeNull();
    expect(matchesAccelerator(key("f", { metaKey: true, altKey: true }), replaceInFile, true)).toBe(
      true,
    );
    expect(matchesAccelerator(key("g", { ctrlKey: true }), goToLine, false)).toBe(true);
  });

  it("keeps the editor defaults off the macOS menu accelerators (#1339)", () => {
    // Hide (Cmd+H), Hide Others (Cmd+Alt+H), Minimize (Cmd+M), Quit (Cmd+Q).
    const menu = ["CmdOrCtrl+H", "CmdOrCtrl+Alt+H", "CmdOrCtrl+M", "CmdOrCtrl+Q"];
    const { findInFile, replaceInFile, goToLine } = DEFAULT_SHORTCUTS;
    for (const accelerator of [findInFile, replaceInFile, goToLine]) {
      expect(menu).not.toContain(accelerator);
    }
    // Option+F types `ƒ` on a Mac: the chord still matches through the key code.
    const optionF = key("ƒ", { metaKey: true, altKey: true, code: "KeyF" });
    expect(matchesAccelerator(optionF, replaceInFile, true)).toBe(true);
  });

  it("does not match a letter chord through the key code of another layout (#1339)", () => {
    // AZERTY Ctrl+Z reports code KeyW, Dvorak Ctrl+X reports KeyB: neither is closeTab or the sidebar.
    const azertyZ = key("z", { ctrlKey: true, code: "KeyW" });
    expect(
      matchShortcut(azertyZ, DEFAULT_SHORTCUTS, {
        mac: false,
        inTerminal: false,
      }),
    ).toBeNull();
    expect(matchesAccelerator(azertyZ, "CmdOrCtrl+W", false)).toBe(false);
  });

  it("does not take AltGr for a Ctrl+Alt letter chord outside macOS (#1339)", () => {
    // Windows reports AltGr as Ctrl+Alt: AltGr+F types `[` on a Hungarian layout.
    const altGrF = key("[", { ctrlKey: true, altKey: true, code: "KeyF" });
    expect(matchesAccelerator(altGrF, DEFAULT_SHORTCUTS.replaceInFile, false)).toBe(false);
    expect(
      matchShortcut(altGrF, DEFAULT_SHORTCUTS, {
        mac: false,
        inTerminal: false,
      }),
    ).toBeNull();
    // The real Ctrl+Alt+F still matches.
    const ctrlAltF = key("f", { ctrlKey: true, altKey: true, code: "KeyF" });
    expect(matchesAccelerator(ctrlAltF, DEFAULT_SHORTCUTS.replaceInFile, false)).toBe(true);
  });

  it("yields the recent-tab keys from a focused terminal (#1006)", () => {
    const inTerm = { mac: false, inTerminal: true };
    expect(matchShortcut(key("Tab", { ctrlKey: true }), DEFAULT_SHORTCUTS, inTerm)).toBe(
      "recentTab",
    );
    expect(
      matchShortcut(key("Tab", { ctrlKey: true, shiftKey: true }), DEFAULT_SHORTCUTS, inTerm),
    ).toBe("recentTabBack");
    expect(matchShortcut(key("b", { ctrlKey: true }), DEFAULT_SHORTCUTS, inTerm)).toBeNull();
  });

  it("leaves Cmd shortcuts to the native menu on macOS", () => {
    expect(matchShortcut(key("b", { metaKey: true }), DEFAULT_SHORTCUTS, mac)).toBeNull();
  });

  it("matches Cmd shortcuts in the webview on macOS without a native menu", () => {
    const palette = key("p", { metaKey: true, shiftKey: true });
    const demo = { ...mac, nativeMenu: false };
    expect(matchShortcut(palette, DEFAULT_SHORTCUTS, demo)).toBe("commandPalette");
    expect(matchShortcut(palette, DEFAULT_SHORTCUTS, { ...mac, nativeMenu: true })).toBeNull();
    // A Cmd shortcut has no use in the program, so a focused terminal yields it too.
    expect(matchShortcut(palette, DEFAULT_SHORTCUTS, { ...demo, inTerminal: true })).toBe(
      "commandPalette",
    );
  });

  it("uses an override and no longer the default of that action", () => {
    const shortcuts = { ...DEFAULT_SHORTCUTS, toggleSidebar: "Ctrl+Alt+B" };
    expect(matchShortcut(key("b", { ctrlKey: true, altKey: true }), shortcuts, other)).toBe(
      "toggleSidebar",
    );
    expect(matchShortcut(key("b", { ctrlKey: true }), shortcuts, other)).toBeNull();
  });

  it("ignores an unbound action, extra modifiers and plain keys", () => {
    const shortcuts = { ...DEFAULT_SHORTCUTS, refresh: "" };
    expect(matchShortcut(key("r", { ctrlKey: true }), shortcuts, other)).toBeNull();
    expect(
      matchShortcut(key("b", { ctrlKey: true, altKey: true }), DEFAULT_SHORTCUTS, other),
    ).toBeNull();
    expect(matchShortcut(key("b"), DEFAULT_SHORTCUTS, other)).toBeNull();
  });

  it("yields Ctrl+Shift and Ctrl+Alt chords from a focused terminal outside macOS", () => {
    const inTerminal = { mac: false, inTerminal: true };
    const palette = key("P", { ctrlKey: true, shiftKey: true });
    expect(matchShortcut(palette, DEFAULT_SHORTCUTS, inTerminal)).toBe("commandPalette");
    const next = key("ArrowRight", { ctrlKey: true, altKey: true });
    expect(matchShortcut(next, DEFAULT_SHORTCUTS, inTerminal)).toBe("nextTab");
  });

  it("keeps plain Ctrl and Alt chords for the program in the terminal", () => {
    const inTerminal = { mac: false, inTerminal: true };
    expect(matchShortcut(key("k", { ctrlKey: true }), DEFAULT_SHORTCUTS, inTerminal)).toBeNull();
    const altShift = { ...DEFAULT_SHORTCUTS, jump: "Alt+Shift+K" };
    const chord = key("K", { altKey: true, shiftKey: true });
    expect(matchShortcut(chord, altShift, inTerminal)).toBeNull();
  });

  it("applies the terminal rule to a rebound shortcut", () => {
    const inTerminal = { mac: false, inTerminal: true };
    const rebound = { ...DEFAULT_SHORTCUTS, toggleSidebar: "Ctrl+Alt+B", jump: "Ctrl+Y" };
    const yielded = key("b", { ctrlKey: true, altKey: true });
    expect(matchShortcut(yielded, rebound, inTerminal)).toBe("toggleSidebar");
    expect(matchShortcut(key("y", { ctrlKey: true }), rebound, inTerminal)).toBeNull();
  });

  it("keeps Ctrl chords for the program in a terminal on macOS", () => {
    const ctrlShift = { ...DEFAULT_SHORTCUTS, jump: "Ctrl+Shift+Y" };
    const chord = key("Y", { ctrlKey: true, shiftKey: true });
    expect(matchShortcut(chord, ctrlShift, { mac: true, inTerminal: true })).toBeNull();
  });

  it("keeps a view's Ctrl+Shift or Ctrl+Alt chord from the program, outside macOS only", () => {
    const send = key("K", { ctrlKey: true, shiftKey: true });
    expect(isViewChordKeptFromTerminal(send, DEFAULT_SHORTCUTS, false)).toBe(true);
    expect(isViewChordKeptFromTerminal(send, DEFAULT_SHORTCUTS, true)).toBe(false);
    const find = key("f", { ctrlKey: true });
    expect(isViewChordKeptFromTerminal(find, DEFAULT_SHORTCUTS, false)).toBe(false);
  });

  // Frozen: the pane focus keys are a contract with the user and the Rust table.
  it("binds the pane focus to CmdOrCtrl+Alt+Down and Up, which the window never runs", () => {
    expect(DEFAULT_SHORTCUTS.focusNextPane).toBe("CmdOrCtrl+Alt+Down");
    expect(DEFAULT_SHORTCUTS.focusPreviousPane).toBe("CmdOrCtrl+Alt+Up");
    const down = key("ArrowDown", { ctrlKey: true, altKey: true });
    expect(matchShortcut(down, DEFAULT_SHORTCUTS, other)).toBeNull();
    const cmdUp = key("ArrowUp", { metaKey: true, altKey: true });
    expect(matchesAccelerator(cmdUp, DEFAULT_SHORTCUTS.focusPreviousPane, true)).toBe(true);
    expect(isViewChordKeptFromTerminal(down, DEFAULT_SHORTCUTS, false)).toBe(true);
  });

  it("passes non-Cmd shortcuts through while a terminal has focus", () => {
    const inTerminal = { mac: false, inTerminal: true };
    expect(matchShortcut(key("b", { ctrlKey: true }), DEFAULT_SHORTCUTS, inTerminal)).toBeNull();
    const withSuper = { ...DEFAULT_SHORTCUTS, toggleSidebar: "Cmd+B" };
    expect(matchShortcut(key("b", { metaKey: true }), withSuper, inTerminal)).toBe("toggleSidebar");
  });
});

describe("formatShortcut", () => {
  it("formats for macOS and other platforms", () => {
    expect(formatShortcut("CmdOrCtrl+Shift+\\", true)).toBe("⇧⌘\\");
    expect(formatShortcut("CmdOrCtrl+Alt+Right", false)).toBe("Ctrl+Alt+Right");
    expect(formatShortcut("", false)).toBe("");
  });
});

describe("toggleOutput", () => {
  it("is bound to CmdOrCtrl+J", () => {
    expect(matchShortcut(key("j", { ctrlKey: true }), DEFAULT_SHORTCUTS, other)).toBe(
      "toggleOutput",
    );
  });
});

describe("jump", () => {
  it("is bound to CmdOrCtrl+K and leaves CmdOrCtrl+J to toggleOutput", () => {
    expect(DEFAULT_SHORTCUTS.jump).toBe("CmdOrCtrl+K");
    // On macOS Cmd+K is the native menu's: the webview skips it.
    expect(matchShortcut(key("k", { metaKey: true }), DEFAULT_SHORTCUTS, mac)).toBeNull();
    expect(matchShortcut(key("k", { ctrlKey: true }), DEFAULT_SHORTCUTS, other)).toBe("jump");
    expect(DEFAULT_SHORTCUTS.toggleOutput).toBe("CmdOrCtrl+J");
  });
});

describe("shortcutKeys", () => {
  it("splits an accelerator into key caps, modifiers first", () => {
    expect(shortcutKeys("CmdOrCtrl+Shift+P", true)).toEqual(["⇧", "⌘", "P"]);
    expect(shortcutKeys("CmdOrCtrl+Shift+P", false)).toEqual(["Ctrl", "Shift", "P"]);
    expect(shortcutKeys("CmdOrCtrl+Alt+Right", false)).toEqual(["Ctrl", "Alt", "Right"]);
  });

  it("joins to the formatted text and is empty for an unbound action", () => {
    expect(shortcutKeys("CmdOrCtrl+B", false).join("+")).toBe(formatShortcut("CmdOrCtrl+B", false));
    expect(shortcutKeys("", false)).toEqual([]);
  });
});

describe("ariaShortcut (#1444)", () => {
  it.each([
    ["CmdOrCtrl+Shift+P", false, "Control+Shift+P"],
    ["CmdOrCtrl+Shift+P", true, "Meta+Shift+P"],
    ["CmdOrCtrl+Alt+Right", false, "Control+Alt+ArrowRight"],
    ["Ctrl+Tab", true, "Control+Tab"],
    ["Ctrl+Space", false, "Control+Space"],
    ["Ctrl+Plus", false, "Control+Plus"],
    ["", false, ""],
  ])("names %s (mac: %s) as %s", (accelerator, onMac, expected) => {
    expect(ariaShortcut(accelerator, onMac)).toBe(expected);
  });
});
