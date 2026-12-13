import { docsAgentsSize } from "./checks.mjs";
import { ratchet, root } from "./ratchet.mts";

ratchet(
  "docs-agents-size",
  docsAgentsSize(root),
  "split the file by topic into docs/agents/<area>/<topic>.md; do not raise the baseline",
);
