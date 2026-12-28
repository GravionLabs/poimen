import { coreImports } from "./checks.mjs";
import { ratchet, root } from "./ratchet.mts";

ratchet(
  "core-imports",
  coreImports(root),
  "features import core, not the other way round: move what core needs into src/app/core (docs/agents/frontend.md)",
);
