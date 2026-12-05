import { readFileSync } from "node:fs";
import { TestBed } from "@angular/core/testing";
import { ModelBars } from "./model-bars";

/** Specs run without the Angular resource transform: give the bars their template from the file. */
export function inlineModelBars(): void {
  TestBed.overrideComponent(ModelBars, {
    set: {
      templateUrl: undefined,
      template: readFileSync("src/app/ui/model-bars/model-bars.html", "utf8"),
    },
  });
}
