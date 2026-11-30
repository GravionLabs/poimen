/** Helpers of the setup specs: fakes for the stores the steps read. */
import { readFileSync } from "node:fs";
import type { Type } from "@angular/core";
import { TestBed } from "@angular/core/testing";

/** JIT cannot resolve `templateUrl` in tests: the component gets the file's text. */
export function useTemplate(component: Type<unknown>, file: string, dir = "onboarding"): void {
  TestBed.overrideComponent(component, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync(`src/app/${dir}/${file}.html`, "utf8"),
    },
  });
}

/** The button with exactly this text. */
export function buttonNamed(root: HTMLElement, text: string): HTMLButtonElement {
  const found = [...root.querySelectorAll("button")].find((b) => b.textContent!.trim() === text);
  if (!found) throw new Error(`no button "${text}"`);
  return found;
}
