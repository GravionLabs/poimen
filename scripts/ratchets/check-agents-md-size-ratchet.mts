import { agentsMdSize } from "./checks.mjs";
import { forbid, root } from "./ratchet.mts";

forbid(
  agentsMdSize(root),
  "cut the AGENTS.md to what code, comments and checks do not show; delete a folder of reference files for agents",
);
