import { cssClassAssertions } from "./checks.mjs";
import { ratchet, root } from "./ratchet.mts";

ratchet(
  "css-class-assertions",
  cssClassAssertions(root),
  "assert what the user sees or can do (role, accessible name, text, a click effect), not a CSS class",
);
