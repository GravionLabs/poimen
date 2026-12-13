// Hand-built sidebar rows. The baseline entry, sidebar/space-card.html: the card header and the pane row are
// treeitems of one tree. They hold buttons (pull request, records, rename field), which a button row cannot nest, they
// are multi-line and draggable, and the tree owns ArrowLeft/ArrowRight and the roving tab stop, which hx-list does not.
import { handBuiltRows } from "./checks.mjs";
import { ratchet, root } from "./ratchet.mts";

ratchet(
  "hand-built-rows",
  handBuiltRows(root),
  "use hx-list-row in an hx-list (docs/agents/frontend/forms-and-rows.md)",
);
