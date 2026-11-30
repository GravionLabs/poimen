import { InjectionToken, type Type } from "@angular/core";

/** A collapsible section of the space panel; its component injects `ActiveSpace`. */
export interface SpacePanelSection {
  id: string;
  title: string;
  component: Type<unknown>;
}

/** The sections in the order shown (ADR 0023: Files, Changes, Checks). Register a section here. */
export const SECTIONS: readonly SpacePanelSection[] = [];

export const SPACE_PANEL_SECTIONS = new InjectionToken<readonly SpacePanelSection[]>(
  "SPACE_PANEL_SECTIONS",
  { providedIn: "root", factory: () => SECTIONS },
);
