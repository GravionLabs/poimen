import { readFileSync } from "node:fs";
import { TestBed } from "@angular/core/testing";
import { SpaceResources } from "./space-resources";

/** Specs run without the Angular resource transform: give the popover its template from the file. */
export function inlineSpaceResources(): void {
  TestBed.overrideComponent(SpaceResources, {
    set: {
      templateUrl: undefined,
      template: readFileSync("src/app/ui/space-resources/space-resources.html", "utf8"),
    },
  });
}
