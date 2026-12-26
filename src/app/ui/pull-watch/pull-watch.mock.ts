import { readFileSync } from "node:fs";
import { TestBed } from "@angular/core/testing";
import { PullWatchMark } from "./pull-watch-mark";

/** Specs run without the Angular resource transform: give the watch mark its template. */
export function inlinePullWatchMark(): void {
  TestBed.overrideComponent(PullWatchMark, {
    set: {
      templateUrl: undefined,
      template: readFileSync("src/app/ui/pull-watch/pull-watch-mark.html", "utf8"),
    },
  });
}
