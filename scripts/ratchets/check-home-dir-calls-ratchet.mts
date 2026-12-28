import { homeDirCalls } from "./checks.mjs";
import { ratchet, root } from "./ratchet.mts";

ratchet(
  "home-dir-calls",
  homeDirCalls(root),
  "take the home directory as an argument: a command takes `home: Home` (src-tauri/src/home.rs) and passes the path on",
);
