import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH } from "./core/ui-state";

const html = readFileSync("src/app/app.html", "utf8");
const ts = readFileSync("src/app/app.ts", "utf8");

describe("app shell (#930)", () => {
  it("lays the frame out with one hx-app-shell and its slots", () => {
    expect(html.match(/<hx-app-shell\b/g)).toHaveLength(1);
    for (const slot of ["toolbar", "activity", "sidebar", "panel", "status"]) {
      expect(html).toContain(`slot="${slot}"`);
    }
  });

  it("keeps the limits and steps of the sidebar and persists through UiState", () => {
    expect(SIDEBAR_MIN_WIDTH).toBe(180);
    expect(SIDEBAR_MAX_WIDTH).toBe(480);
    // The limits follow the window width (`shell-fit.ts`).
    expect(html).toContain('[minWidth]="shellWidth.sidebarMin"');
    expect(html).toContain('[maxWidth]="shellWidth.sidebarMax()"');
    expect(html).toContain('[step]="10"');
    expect(html).toContain('(sidebarChange)="onSidebarChange($event)"');
  });

  it("creates the sidebar view only while the sidebar is expanded", () => {
    expect(html).toMatch(
      /@if \(!ui\.sidebarCollapsed\(\)\) \{\s*@if \(ui\.activeView\(\) === "explorer"\)/,
    );
  });

  it("shows the start page when the loaded snapshot has no spaces and no tab is open (#1444)", () => {
    expect(html).toMatch(
      /@if \(editor\.openIds\(\)\.size\) \{[\s\S]*?\} @else if \(store\.loaded\(\) && !store\.all\(\)\.spaces\.length\) \{\s*<app-start-page \/>/,
    );
  });

  it("puts the palette button under the activity bar at the bottom left (#2384)", () => {
    expect(html).toMatch(
      /<div slot="activity" class="activity">\s*<hx-activity-bar\b[\s\S]*?\/>\s*<app-palette-launcher \/>\s*<\/div>/,
    );
    expect(ts).toContain("PaletteLauncher,");
  });

  it("has no own resizer", () => {
    expect(html).not.toContain("resizer");
    expect(ts).not.toMatch(/dragStart|dragMove|dragEnd|resizeKey/);
  });

  it("starts the services of the panes, the look and the spaces before the store (#2780)", () => {
    const order = [
      "inject(SpaceFollow).start()",
      "inject(PaneStatusWatch).start(",
      "inject(Look).start()",
      "this.store.start()",
    ].map((call) => ts.indexOf(call));
    expect(order.every((at) => at >= 0)).toBe(true);
    expect(order).toEqual([...order].sort((a, b) => a - b));
  });
});
