import { importCircles } from "./checks.mjs";
import { forbid, root } from "./ratchet.mts";

forbid(
  importCircles(root),
  "break the circle: move what both sides need into a file that imports neither, or use `import type` for a type",
);
