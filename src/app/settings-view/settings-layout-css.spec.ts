import { readdirSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import type { TemplateRef } from "@angular/core";
import { describe, expect, it } from "vitest";
import { sandboxPages, type SandboxTemplates } from "./sandbox-settings";
import { backendPages, type BackendTemplates, type BackendValues } from "./backend-settings";
import { generalPages, type GeneralValues } from "./general-settings";
import { workspacePages, type WorkspaceToggles } from "./workspace-settings";

const css = (path: string): string => readFileSync(path, "utf8");

/**
 * The shell rule belongs to the settings view alone: in a stylesheet a child page shared, a flex host
 * with `overflow: hidden` clipped its text and squeezed its fields.
 */
describe("settings page styles", () => {
  it("gives the flex shell to the settings view alone", () => {
    const dir = "src/app/settings-view";
    const users = readdirSync(dir)
      .filter((file) => file.endsWith(".ts") && !file.endsWith(".spec.ts"))
      .filter((file) => css(`${dir}/${file}`).includes('"./settings-view.css"'));
    expect(users).toEqual(["settings-view.ts"]);
    expect(css(`${dir}/settings-view.css`)).toMatch(/:host\s*\{[^}]*display:\s*flex/);
  });

  it("leaves the page width to the helix page container: 800px, 1200px for wide pages", () => {
    for (const file of readdirSync("src/app/settings-view").filter((f) => f.endsWith(".css"))) {
      expect(css(`src/app/settings-view/${file}`)).not.toMatch(/max-width:\s*(800|1200)px/);
    }
    const helix = css(
      fileURLToPath(import.meta.resolve("@gravionlabs/helix-app")).replace(/[^/\\]+$/, "") +
        "gravionlabs-helix-app.mjs",
    );
    expect(helix).toMatch(/\.hx-settings-page\{[^}]*max-width:800px/);
    expect(helix).toMatch(/\.hx-settings-page-wide\{[^}]*max-width:1200px/);
  });

  it("marks the pages with tables or editors as wide", () => {
    const toggle = { get: () => false, set: () => Promise.resolve() };
    const toggles: WorkspaceToggles = {
      showHidden: toggle,
      paletteSource: () => toggle,
      fileLinksOpen: { get: () => "external", set: () => Promise.resolve() },
      schedulesPaused: toggle,
    };
    const pages = [
      ...workspacePages(() => {
        throw new Error("no template is read");
      }, toggles),
      ...backendPages(() => ({}) as BackendTemplates, {
        writeError: () => null,
      } as unknown as BackendValues),
      ...sandboxPages(() => ({}) as SandboxTemplates),
      ...generalPages(
        () => ({}) as TemplateRef<unknown>,
        {} as GeneralValues,
        () => ({}) as TemplateRef<unknown>,
      ),
    ];
    expect(pages.filter((p) => p.wide).map((p) => p.id)).toEqual([
      "spaces",
      "layouts",
      "snippets",
      "repo-groups",
      "source-roots",
      "board-lanes",
      "palette",
      "schedules",
      "keyboard",
      "machines",
      "sandbox-profiles",
      "sandbox-hosts",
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
