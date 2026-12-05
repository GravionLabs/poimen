import type { TemplateRef } from "@angular/core";
import { describe, expect, it } from "vitest";
import { commandView, projectRail } from "./project-rail";

const icon = {} as TemplateRef<unknown>;
const views = [
  { id: "files", title: "Files" },
  { id: "changes", title: "Changes" },
];
const icons = new Map([
  ["files", icon],
  ["changes", icon],
]);

describe("project rail", () => {
  it("is one item per view in the given order, with the shortcut while one is bound", () => {
    const rail = projectRail({ label: (a) => (a === "toggleProjectFiles" ? "Ctrl+1" : "") });
    expect(rail.items(views, icons)).toEqual([
      { id: "files", label: "Files (Ctrl+1)", icon, position: "top" },
      { id: "changes", label: "Changes", icon, position: "top" },
    ]);
  });

  it("has no item for a view without an icon or without views", () => {
    const rail = projectRail({ label: () => null });
    expect(rail.items(views, new Map([["files", icon]])).map((i) => i.id)).toEqual(["files"]);
    expect(rail.items([], icons)).toEqual([]);
  });

  it("maps a command to its view", () => {
    expect(commandView("toggleProjectChecks")).toBe("checks");
    expect(commandView("toggleSpacePanel")).toBeUndefined();
  });
});
