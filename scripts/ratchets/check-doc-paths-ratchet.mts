import { docPaths } from "./checks.mjs";
import { ratchet, root } from "./ratchet.mts";

ratchet("doc-paths", docPaths(root), "correct the path in AGENTS.md or docs/agents/");
