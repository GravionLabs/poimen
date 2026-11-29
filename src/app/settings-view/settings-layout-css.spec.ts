import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import type { TemplateRef } from "@angular/core";
import { describe, expect, it } from "vitest";
import { backendPages, type BackendTemplates, type BackendValues } from "./backend-settings";
import { settingsPages } from "./settings-pages";
import { workspacePages, type WorkspaceToggles } from "./workspace-settings";

const css = (path: string): string => readFileSync(path, "utf8");

/**
 * `settings-view.css` is shared by the settings view and its child pages (layouts, templates, import
 * panel). A bare `:host` there made every child a flex row with `overflow: hidden`: text clipped
 * and fields squeezed. The shell rule must only match the view that sets `settings-root`.
 */
describe("settings page styles", () => {
  it("scopes the flex shell to the settings view itself", () => {
    const text = css("src/app/settings-view/settings-view.css");
    expect(text).not.toMatch(/(^|\n):host\s*\{/);
    expect(text).toMatch(/:host\(\.settings-root\)\s*\{[^}]*display:\s*flex/);
  });

  it("leaves the page width to the helix page container: 800px, 1200px for wide pages", () => {
    const own = css("src/app/settings-view/settings-view.css");
    expect(own).not.toMatch(/max-width:\s*(800|1200)px/);
    const helix = css(
      fileURLToPath(import.meta.resolve("@gravionlabs/helix-desktop")).replace(/[^/\\]+$/, "") +
        "gravionlabs-helix-desktop.mjs",
    );
    expect(helix).toMatch(/\.hx-settings-page\{[^}]*max-width:800px/);
    expect(helix).toMatch(/\.hx-settings-page-wide\{[^}]*max-width:1200px/);
  });

  it("marks the pages with tables or editors as wide", () => {
    const toggle = { get: () => false, set: () => Promise.resolve() };
    const toggles: WorkspaceToggles = {
      showHidden: toggle,
      paletteSource: () => toggle,
      schedulesPaused: toggle,
    };
    const pages = [
      ...workspacePages(() => {
        throw new Error("no template is read");
      }, toggles),
      ...backendPages(() => ({}) as BackendTemplates, {
        writeError: () => null,
      } as unknown as BackendValues),
      ...settingsPages(() => ({}) as TemplateRef<unknown>),
    ];
    expect(pages.filter((p) => p.wide).map((p) => p.id)).toEqual([
      "spaces",
      "layouts",
      "snippets",
      "palette",
      "schedules",
      "keyboard",
      "machines",
    ]);
  });
});

/** A tab is as wide as its content; `--tab-width` is only the maximum (no empty space after the close button). */
describe("tab width", () => {
  it("sizes a tab by its content up to the shared maximum", () => {
    const text = css("src/app/ui/helix-candidates/tab-bar/tab-bar.css");
    const tab = /\n\.tab\s*\{([^}]*)\}/.exec(text)?.[1] ?? "";
    expect(tab).toMatch(/width:\s*auto/);
    expect(tab).toMatch(/max-width:\s*var\(--tab-width\)/);
    expect(tab).not.toMatch(/(^|[^-])width:\s*var\(--tab-width\)/);
  });
});
