import { readFileSync } from "node:fs";
import { TestBed } from "@angular/core/testing";
import { TerminalResources } from "./terminal-resources";

/** Specs run without the Angular resource transform: give the popover its template from the file. */
export function inlineTerminalResources(): void {
  TestBed.overrideComponent(TerminalResources, {
    set: {
      templateUrl: undefined,
      template: readFileSync("src/app/ui/terminal-resources/terminal-resources.html", "utf8"),
    },
  });
}
