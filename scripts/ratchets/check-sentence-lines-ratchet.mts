import { sentenceLines } from "./checks.mjs";
import { forbid, root } from "./ratchet.mts";

forbid(
  sentenceLines(root),
  "put each sentence on its own line (the rendered text does not change)",
);
