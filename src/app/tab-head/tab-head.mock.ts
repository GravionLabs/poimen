import { readFileSync } from "node:fs";
import { TestBed } from "@angular/core/testing";
import { inlineModelBars } from "../ui/model-bars/model-bars.mock";
import { inlinePauseIcon } from "../ui/pause/pause.mock";
import { inlinePullWatchMark } from "../ui/pull-watch/pull-watch.mock";
import { TabHead } from "./tab-head";

/** Specs run without the Angular resource transform: give the head its template from the file. */
export function inlineTabHead(): void {
  inlineModelBars();
  inlinePauseIcon();
  inlinePullWatchMark();
  TestBed.overrideComponent(TabHead, {
    set: {
      templateUrl: undefined,
      template: readFileSync("src/app/tab-head/tab-head.html", "utf8"),
    },
  });
}
