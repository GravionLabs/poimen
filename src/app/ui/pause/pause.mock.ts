import { readFileSync } from "node:fs";
import { TestBed } from "@angular/core/testing";
import { PauseBanner } from "./pause-banner";
import { PauseIcon } from "./pause-icon";

const template = (name: string) => readFileSync(`src/app/ui/pause/${name}.html`, "utf8");

/** Specs run without the Angular resource transform: give the pause marks their templates. */
export function inlinePauseIcon(): void {
  TestBed.overrideComponent(PauseIcon, {
    set: { templateUrl: undefined, template: template("pause-icon") },
  });
}

export function inlinePauseBanner(): void {
  TestBed.overrideComponent(PauseBanner, {
    set: { templateUrl: undefined, template: template("pause-banner") },
  });
}
