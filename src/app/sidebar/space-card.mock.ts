import { readFileSync } from "node:fs";
import { TestBed } from "@angular/core/testing";
import { inlineModelBars } from "../ui/model-bars/model-bars.mock";
import { inlinePauseIcon } from "../ui/pause/pause.mock";
import { inlinePullWatchMark } from "../ui/pull-watch/pull-watch.mock";
import { inlineSpaceResources } from "../ui/space-resources/space-resources.mock";
import { inlinePortTags } from "../ui/port-tags/port-tags.mock";
import { inlineTerminalResources } from "../ui/terminal-resources/terminal-resources.mock";
import { SpaceCard } from "./space-card";

/** Specs run without the Angular resource transform: give the card its template from the file. */
export function inlineSpaceCard(): void {
  inlineModelBars();
  inlinePauseIcon();
  inlinePullWatchMark();
  inlinePortTags();
  inlineTerminalResources();
  inlineSpaceResources();
  TestBed.overrideComponent(SpaceCard, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/sidebar/space-card.html", "utf8"),
    },
  });
}
