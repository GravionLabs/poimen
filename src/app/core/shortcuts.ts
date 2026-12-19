export const SHORTCUT_ACTIONS = [
  "newTerminal",
  "closeTab",
  "closeAll",
  "refresh",
  "toggleSidebar",
  "toggleOutput",
  "toggleSpacePanel",
  "toggleProjectFiles",
  "toggleProjectChanges",
  "toggleProjectChecks",
  "openPaneEditor",
  "quickOpen",
  "splitRight",
  "splitDown",
  "focusNextPane",
  "focusPreviousPane",
  "zoomIn",
  "zoomOut",
  "zoomReset",
  "commandPalette",
  "jump",
  "nextWaiting",
  "openAgents",
  "nextTab",
  "previousTab",
  "recentTab",
  "recentTabBack",
  "showShortcuts",
  "find",
  "findInFile",
  "replaceInFile",
  "goToLine",
  "sendSelectionToAgent",
] as const;

export type ShortcutAction = (typeof SHORTCUT_ACTIONS)[number];
export type Shortcuts = Record<ShortcutAction, string>;

/** VS Code style defaults; `settings.rs` holds the same table and validates the overrides. */
export const DEFAULT_SHORTCUTS: Shortcuts = {
  newTerminal: "CmdOrCtrl+T",
  closeTab: "CmdOrCtrl+W",
  closeAll: "CmdOrCtrl+Shift+W",
  refresh: "CmdOrCtrl+R",
  toggleSidebar: "CmdOrCtrl+B",
  toggleOutput: "CmdOrCtrl+J",
  toggleSpacePanel: "CmdOrCtrl+L",
  toggleProjectFiles: "",
  toggleProjectChanges: "",
  toggleProjectChecks: "",
  openPaneEditor: "CmdOrCtrl+Shift+E",
  quickOpen: "CmdOrCtrl+P",
  splitRight: "CmdOrCtrl+\\",
  splitDown: "CmdOrCtrl+Shift+\\",
  focusNextPane: "CmdOrCtrl+Alt+Down",
  focusPreviousPane: "CmdOrCtrl+Alt+Up",
  zoomIn: "CmdOrCtrl+=",
  zoomOut: "CmdOrCtrl+-",
  zoomReset: "CmdOrCtrl+0",
  commandPalette: "CmdOrCtrl+Shift+P",
  jump: "CmdOrCtrl+K",
  nextWaiting: "CmdOrCtrl+Shift+A",
  openAgents: "CmdOrCtrl+Shift+B",
  nextTab: "CmdOrCtrl+Alt+Right",
  previousTab: "CmdOrCtrl+Alt+Left",
  recentTab: "Ctrl+Tab",
  recentTabBack: "Ctrl+Shift+Tab",
  showShortcuts: "CmdOrCtrl+/",
  find: "CmdOrCtrl+Shift+F",
  findInFile: "CmdOrCtrl+F",
  replaceInFile: "CmdOrCtrl+Alt+F",
  goToLine: "CmdOrCtrl+G",
  sendSelectionToAgent: "CmdOrCtrl+Shift+K",
};

/** Accepts the resolved `shortcuts` of the settings payload; anything else keeps the default. */
export function parseShortcuts(raw: unknown): Shortcuts {
  const out = { ...DEFAULT_SHORTCUTS };
  if (typeof raw !== "object" || raw === null) return out;
  const r = raw as Record<string, unknown>;
  for (const action of SHORTCUT_ACTIONS) {
    if (typeof r[action] === "string") out[action] = r[action];
  }
  return out;
}

export interface Chord {
  meta: boolean;
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
  /** Lowercase `KeyboardEvent.key`. */
  key: string;
}

const NAMED_KEYS: Record<string, string> = {
  left: "arrowleft",
  right: "arrowright",
  up: "arrowup",
  down: "arrowdown",
  plus: "+",
  space: " ",
  esc: "escape",
};

/** `event.code` of punctuation keys, for layouts where Shift or Alt changes `event.key`. */
const CODES: Record<string, string> = {
  "\\": "Backslash",
  "=": "Equal",
  "-": "Minus",
  "[": "BracketLeft",
  "]": "BracketRight",
  ",": "Comma",
  ".": "Period",
  "/": "Slash",
  ";": "Semicolon",
  "'": "Quote",
  "`": "Backquote",
};

/** Parses `CmdOrCtrl+Shift+W` style text; `null` for an empty (unbound) or unreadable one. */
export function parseChord(accelerator: string, mac: boolean): Chord | null {
  const parts = accelerator.split("+").map((p) => p.trim());
  const key = parts.pop();
  if (!key) return null;
  const chord: Chord = {
    meta: false,
    ctrl: false,
    alt: false,
    shift: false,
    key: "",
  };
  for (const part of parts) {
    switch (part.toLowerCase()) {
      case "cmdorctrl":
        if (mac) chord.meta = true;
        else chord.ctrl = true;
        break;
      case "cmd":
      case "meta":
      case "super":
        chord.meta = true;
        break;
      case "ctrl":
        chord.ctrl = true;
        break;
      case "alt":
        chord.alt = true;
        break;
      case "shift":
        chord.shift = true;
        break;
      default:
        return null;
    }
  }
  const lower = key.toLowerCase();
  chord.key = NAMED_KEYS[lower] ?? lower;
  return chord;
}

type KeyLike = Pick<KeyboardEvent, "key" | "metaKey" | "ctrlKey" | "altKey" | "shiftKey"> &
  Partial<Pick<KeyboardEvent, "code">>;

function matches(event: KeyLike, chord: Chord, mac: boolean): boolean {
  if (
    event.metaKey !== chord.meta ||
    event.ctrlKey !== chord.ctrl ||
    event.altKey !== chord.alt ||
    event.shiftKey !== chord.shift
  ) {
    return false;
  }
  if (event.key.toLowerCase() === chord.key) return true;
  // Option changes `key` on macOS (`ƒ` for Option+F): a letter falls back to its `code`, only
  // on macOS with Alt held. A letter on another layout (AZERTY Ctrl+Z is `KeyW`) never matches,
  // and neither does AltGr on Windows (Ctrl+Alt, AltGr+F types `[` on a Hungarian layout).
  const letter =
    mac && chord.alt && /^[a-z]$/.test(chord.key) ? `Key${chord.key.toUpperCase()}` : undefined;
  const code = letter ?? CODES[chord.key];
  return code !== undefined && event.code === code;
}

/** Shortcut text for a menu or tooltip: `⌘⇧W` on macOS, `Ctrl+Shift+W` elsewhere. */
export function formatShortcut(accelerator: string, mac: boolean): string {
  return shortcutKeys(accelerator, mac).join(mac ? "" : "+");
}

/** The keys of an accelerator one by one (modifiers first), for key caps; empty when it does not parse. */
export function shortcutKeys(accelerator: string, mac: boolean): string[] {
  const chord = parseChord(accelerator, mac);
  if (!chord) return [];
  const key = chord.key.startsWith("arrow") ? chord.key.slice(5) : chord.key;
  const label = key.length === 1 ? key.toUpperCase() : key[0].toUpperCase() + key.slice(1);
  if (mac) {
    return [
      chord.ctrl && "⌃",
      chord.alt && "⌥",
      chord.shift && "⇧",
      chord.meta && "⌘",
      label,
    ].filter((k): k is string => k !== false);
  }
  return [
    chord.meta && "Super",
    chord.ctrl && "Ctrl",
    chord.alt && "Alt",
    chord.shift && "Shift",
    label,
  ].filter((k): k is string => k !== false);
}

/** The `aria-keyshortcuts` value of an accelerator; empty when it does not parse. */
export function ariaShortcut(accelerator: string, mac: boolean): string {
  const chord = parseChord(accelerator, mac);
  if (!chord) return "";
  const named: Record<string, string> = { " ": "Space", "+": "Plus" };
  const key =
    named[chord.key] ??
    chord.key.replace(/^(arrow)?(.)/, (_, arrow: string | undefined, first: string) =>
      arrow ? `Arrow${first.toUpperCase()}` : first.toUpperCase(),
    );
  return [
    chord.meta && "Meta",
    chord.ctrl && "Control",
    chord.alt && "Alt",
    chord.shift && "Shift",
    key,
  ]
    .filter((k): k is string => k !== false)
    .join("+");
}

/** Actions a focused terminal yields whatever their chord (the program has no use for them). */
const TERMINAL_KEYS: readonly ShortcutAction[] = ["recentTab", "recentTabBack"];

/** Actions a view matches itself while it has the focus; the window never runs them (#1403). */
const VIEW_ACTIONS: readonly ShortcutAction[] = [
  "quickOpen",
  "sendSelectionToAgent",
  "findInFile",
  "replaceInFile",
  "goToLine",
  "focusNextPane",
  "focusPreviousPane",
];

/** Outside macOS a focused terminal yields a table chord with Ctrl+Shift or Ctrl+Alt (#2306). */
function isAppChord(chord: Chord, mac: boolean): boolean {
  return !mac && chord.ctrl && (chord.shift || chord.alt);
}

/**
 * Whether `event` is such a chord of a view's own action: nothing in a terminal runs it, but the
 * program in the pane must not get it either.
 */
export function isViewChordKeptFromTerminal(
  event: KeyLike,
  shortcuts: Shortcuts,
  mac: boolean,
): boolean {
  return VIEW_ACTIONS.some((action) => {
    const chord = parseChord(shortcuts[action], mac);
    return chord !== null && isAppChord(chord, mac) && matches(event, chord, mac);
  });
}

/**
 * Whether `event` is the chord of `accelerator`. For a view's own action: also a Cmd chord on
 * macOS, which no menu item carries.
 */
export function matchesAccelerator(event: KeyLike, accelerator: string, mac: boolean): boolean {
  const chord = parseChord(accelerator, mac);
  return chord !== null && matches(event, chord, mac);
}

export interface MatchContext {
  mac: boolean;
  /** A native menu carries the Cmd accelerators (the Tauri app); absent means it does. */
  nativeMenu?: boolean;
  /** The key event happened inside a terminal that has focus. */
  inTerminal: boolean;
}

/**
 * The action a key event triggers, or `null`. Two rules keep terminals usable: a focused terminal
 * only yields shortcuts that use Cmd, outside macOS also Ctrl+Shift and Ctrl+Alt ones, and the
 * recent-tab keys (everything else belongs to the program in the pane), and on macOS Cmd shortcuts
 * are the native menu's (its accelerators), so the webview skips them when there is such a menu.
 */
export function matchShortcut(
  event: KeyLike,
  shortcuts: Shortcuts,
  context: MatchContext,
): ShortcutAction | null {
  if (context.mac && context.nativeMenu !== false && event.metaKey) return null;
  for (const action of SHORTCUT_ACTIONS) {
    if (VIEW_ACTIONS.includes(action)) continue;
    const chord = parseChord(shortcuts[action], context.mac);
    if (!chord || !matches(event, chord, context.mac)) continue;
    // The recent-tab keys must reach the app also from a terminal (#1006).
    const yielded = chord.meta || isAppChord(chord, context.mac) || TERMINAL_KEYS.includes(action);
    if (context.inTerminal && !yielded) return null;
    return action;
  }
  return null;
}

export function isMac(): boolean {
  return typeof navigator !== "undefined" && /Mac/i.test(navigator.platform);
}
