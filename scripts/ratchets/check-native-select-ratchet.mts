// Native selects in TypeScript, which ESLint does not read; templates are held by helix/no-raw-control with the
// allowlist scripts/lint/helix-allow.json.
import { nativeSelects } from "./checks.mjs";
import { ratchet, root } from "./ratchet.mts";

ratchet("native-select", nativeSelects(root), "use <hx-select> (docs/STYLEGUIDE.md)");
