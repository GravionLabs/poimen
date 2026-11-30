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

/** A collapsible section of the space panel; its component injects `ActiveSpace`. */
export interface SpacePanelSection {
  id: string;
  title: string;
  component: Type<unknown>;
  /** Without it the section always shows; `false` hides it, header and all. */
  visible?: (context: SectionContext) => boolean;
}

/** The sections in the order shown (ADR 0023: Files, Changes, Checks). Register a section here. */
export const SECTIONS: readonly SpacePanelSection[] = [
  { id: "files", title: "Files", component: FilesSection },
  {
    id: "changes",
    title: "Changes",
    component: ChangesSection,
    visible: ({ node }) => !!node?.repo,
  },
  {
    id: "checks",
    title: "Checks",
    component: ChecksSection,
    visible: ({ pull }) => !!pull,
  },
];

export const SPACE_PANEL_SECTIONS = new InjectionToken<readonly SpacePanelSection[]>(
  "SPACE_PANEL_SECTIONS",
  { providedIn: "root", factory: () => SECTIONS },
);
