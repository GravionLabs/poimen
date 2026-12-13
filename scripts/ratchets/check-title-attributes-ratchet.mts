import { titleAttributes } from "./checks.mjs";
import { ratchet, root } from "./ratchet.mts";

ratchet(
  "title-attributes",
  titleAttributes(root),
  'use hx-tooltip, not title (docs/STYLEGUIDE.md "Tooltips")',
);
