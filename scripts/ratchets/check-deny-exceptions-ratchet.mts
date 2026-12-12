import { denyExceptions } from "./checks.mjs";
import { forbid, root } from "./ratchet.mts";

forbid(
  denyExceptions(root),
  'give the exception in src-tauri/deny.toml a reason with "expires YYYY-MM-DD" in the future, or remove it',
);
