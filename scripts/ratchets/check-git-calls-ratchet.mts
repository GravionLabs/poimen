import { gitCalls } from "./checks.mjs";
import { forbid, root } from "./ratchet.mts";

forbid(
  gitCalls(root),
  "start git with poimen_core::git_command::git (or git_outside, in_repository), so a repository a sandboxed agent wrote cannot run a program outside the sandbox",
);
