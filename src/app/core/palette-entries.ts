// What the palette finds in a repository: the entries the settings can hide.

/** Wire shape of `DetectedEntry` (`poimen_core::detect`): a command found in the repository. */
export interface DetectedEntry {
  source: string;
  name: string;
  /** The command line of the script, for the user. */
  description: string;
}

/** The source of the skills of the repository (`poimen_core::detect::skills`). */
export const SKILLS_SOURCE = "skills";

/** Whether a detected entry is a skill: it is sent to an agent as `/<name>`, not run. */
export function isSkill(entry: DetectedEntry): boolean {
  return entry.source === SKILLS_SOURCE;
}
