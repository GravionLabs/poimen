// Plain buttons in TypeScript, which ESLint does not read; templates are held by helix/no-raw-control with the
// allowlist scripts/lint/helix-allow.json. The baseline entries:
// - changes/comment-extension.ts: built with createElement inside CodeMirror widgets, where hx-button cannot run
// - ui/dialog-shell/dialog-contract.ts: test helper, the plain opener button of the dialog contract
import { rawButtons } from "./checks.mjs";
import { ratchet, root } from "./ratchet.mts";

ratchet("raw-button", rawButtons(root), "use <button hx-button> (docs/STYLEGUIDE.md)");
