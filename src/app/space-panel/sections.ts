import { InjectionToken, type Type } from "@angular/core";
import type { BranchPull, SpaceNode } from "../core/snapshot";
import { ChangesSection } from "./changes-section";
import { ChecksSection } from "./checks-section";
import { FilesSection } from "./files-section";

/** What the panel knows of the active space without reading anything itself. */
export interface SectionContext {
  /** The space as the store sees it; `repo` is set only inside a git repository. */
  node?: SpaceNode;
  /** The pull request of the branch of the space's directory. */
  pull?: BranchPull;
}

/** A view of the space panel, one at a time (#1632); its component injects `ActiveSpace`. */
export interface SpacePanelSection {
  id: string;
  title: string;
  component: Type<unknown>;
  /** SVG path data of the rail item (16x16 box, stroked). */
  icon: string;
  /** Without it the view always shows; `false` hides it and its rail item. */
  visible?: (context: SectionContext) => boolean;
}

/** The sections in the order shown (ADR 0023: Files, Changes, Checks); each has a rail item. Register a section here. */
export const SECTIONS: readonly SpacePanelSection[] = [
  { id: "files", title: "Files", component: FilesSection, icon: "M2.5 3.5h4l1.5 1.5h5.5v7.5h-11z" },
  {
    id: "changes",
    title: "Changes",
    component: ChangesSection,
    icon: "M5 3v10M11 3v10M5 6.5h3.5M11 9.5H7.5",
    visible: ({ node }) => !!node?.repo,
  },
  {
    id: "checks",
    title: "Checks",
    component: ChecksSection,
    icon: "M3 8.5l3 3 7-7",
    visible: ({ pull }) => !!pull,
  },
];

export const SPACE_PANEL_SECTIONS = new InjectionToken<readonly SpacePanelSection[]>(
  "SPACE_PANEL_SECTIONS",
  { providedIn: "root", factory: () => SECTIONS },
);
