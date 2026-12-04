import { readFileSync } from "node:fs";
import { TestBed } from "@angular/core/testing";
import { inlineModelBars } from "../ui/model-bars/model-bars.mock";
import { inlinePortTags } from "../ui/port-tags/port-tags.mock";
import { TabHead } from "./tab-head";

/** Specs run without the Angular resource transform: give the head its template from the file. */
export function inlineTabHead(): void {
  inlineModelBars();
  inlinePortTags();
  TestBed.overrideComponent(TabHead, {
    set: {
      templateUrl: undefined,
      template: readFileSync("src/app/tab-head/tab-head.html", "utf8"),
    },
  });
}
