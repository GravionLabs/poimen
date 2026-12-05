import { readFileSync } from "node:fs";
import { TestBed } from "@angular/core/testing";
import { PortTags } from "./port-tags";

/** Specs run without the Angular resource transform: give the tags their template from the file. */
export function inlinePortTags(): void {
  TestBed.overrideComponent(PortTags, {
    set: {
      templateUrl: undefined,
      template: readFileSync("src/app/ui/port-tags/port-tags.html", "utf8"),
    },
  });
}
