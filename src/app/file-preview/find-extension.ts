import type { Extension } from "@codemirror/state";
import {
  closeSearchPanel,
  gotoLine,
  highlightSelectionMatches,
  openSearchPanel,
  search,
  searchPanelOpen,
} from "@codemirror/search";
import { EditorView, ViewPlugin } from "@codemirror/view";
import type { Keymap } from "../core/keymap";

/** The search panel and its matches from the tokens of the app. */
const findTheme = EditorView.theme({
  ".cm-panels": {
    backgroundColor: "var(--term-bg)",
    color: "var(--term-fg)",
    borderColor: "var(--h-content-border-color, var(--term-ansi-8))",
    fontFamily: "var(--font-ui, inherit)",
    fontSize: "var(--h-font-size-xs)",
  },
  ".cm-panel.cm-search input, .cm-panel.cm-search button": {
    fontSize: "inherit",
    color: "var(--term-fg)",
    backgroundColor: "var(--term-bg)",
    border: "1px solid var(--h-content-border-color, var(--term-ansi-8))",
    borderRadius: "var(--h-border-radius-sm)",
  },
  ".cm-panel.cm-search button": { backgroundImage: "none", cursor: "pointer" },
  ".cm-panel.cm-search label": { color: "var(--term-fg)" },
  ".cm-panel.cm-search [name=close]": { color: "var(--term-fg)", border: "none" },
  ".cm-searchMatch": {
    backgroundColor: "color-mix(in srgb, var(--term-ansi-3) 30%, transparent)",
  },
  ".cm-searchMatch.cm-searchMatch-selected": {
    backgroundColor: "color-mix(in srgb, var(--term-ansi-3) 60%, transparent)",
  },
  ".cm-selectionMatch": {
    backgroundColor: "color-mix(in srgb, var(--term-ansi-4) 25%, transparent)",
  },
});

/** Escape typed in the panel or the go-to-line dialog closes it there and goes no further. */
const panelEscape = ViewPlugin.define((view) => {
  const listener = (event: KeyboardEvent) => {
    if (event.key === "Escape" && !view.contentDOM.contains(event.target as Node | null)) {
      if (searchPanelOpen(view.state)) {
        closeSearchPanel(view);
        view.focus();
      }
      event.preventDefault();
      event.stopPropagation();
    }
  };
  view.dom.addEventListener("keydown", listener);
  return { destroy: () => view.dom.removeEventListener("keydown", listener) };
});

/**
 * Find, replace and go to line of an editor, on the chords of the shortcut registry (`findInFile`,
 * `replaceInFile`, `goToLine`; they are view actions, so the window never runs them). Replace only
 * works while the text is editable. Escape closes the search panel and goes no further; without a
 * panel it passes on to what surrounds the editor.
 */
export function findExtension(keymap: Keymap): Extension {
  return [
    search({ top: true }),
    highlightSelectionMatches(),
    findTheme,
    panelEscape,
    EditorView.domEventHandlers({
      keydown(event, view) {
        if (event.key === "Escape") {
          if (!searchPanelOpen(view.state)) return false;
          closeSearchPanel(view);
          view.focus();
          event.preventDefault();
          event.stopPropagation();
          return true;
        }
        if (keymap.is("findInFile", event)) {
          event.preventDefault();
          return openSearchPanel(view);
        }
        if (keymap.is("replaceInFile", event)) {
          event.preventDefault();
          // A read-only text has no replace field; the panel then only finds.
          return openSearchPanel(view);
        }
        if (keymap.is("goToLine", event)) {
          event.preventDefault();
          return gotoLine(view);
        }
        return false;
      },
    }),
  ];
}
