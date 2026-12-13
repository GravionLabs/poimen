import { agentsMdSize } from "./checks.mjs";
import { forbid, root } from "./ratchet.mts";

forbid(agentsMdSize(root), "move text to docs/agents/<area>.md");
