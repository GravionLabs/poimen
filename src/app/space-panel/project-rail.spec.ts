import type { TemplateRef } from "@angular/core";
import { describe, expect, it } from "vitest";
import { PROJECT_ITEM_ID, projectRail } from "./project-rail";

const icon = {} as TemplateRef<unknown>;

describe("project rail", () => {
  it("is one item named Project, with the shortcut while one is bound", () => {
    const rail = projectRail({ label: () => "Ctrl+L" });
    expect(rail.id).toBe(PROJECT_ITEM_ID);
    expect(rail.items(icon)).toEqual([
      { id: PROJECT_ITEM_ID, label: "Project (Ctrl+L)", icon, position: "top" },
    ]);
  });

  it("names only Project without a shortcut", () => {
    expect(projectRail({ label: () => null }).items(icon)[0].label).toBe("Project");
  });
});
