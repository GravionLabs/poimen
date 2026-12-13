import { maxLines } from "./checks.mjs";
import { ratchet, root } from "./ratchet.mts";

ratchet("max-lines", maxLines(root), "split the file; do not raise the baseline");
