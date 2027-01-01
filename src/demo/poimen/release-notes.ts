// The answer of `release_notes` on the demo: enough text that the dialog scrolls.
import type { HxReleaseNote } from "@gravionlabs/helix-app";

const notes = (topic: string): string =>
  [
    "### Features",
    ...Array.from({ length: 8 }, (_, i) => `- **${topic}**: change ${i + 1} of this release`),
    "",
    "[Full changelog](https://github.com/GravionLabs/poimen/blob/main/CHANGELOG.md)",
  ].join("\n");

export const RELEASE_NOTES: readonly HxReleaseNote[] = [
  { version: "0.31.0", notes: notes("spaces") },
  { version: "0.30.0", notes: notes("terminals") },
  { version: "0.29.0", notes: notes("github") },
];
