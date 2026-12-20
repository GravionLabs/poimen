// The `srt` poimen ships (ADR 0044): the command line of @anthropic-ai/sandbox-runtime, with one addition. Its
// library asks a callback about every host no rule allows; here it allows the user's own hosts, read anew for each,
// keeps them out of TLS termination, and appends every host it refuses to a file poimen-server reads.
// build-srt.mts compiles this file.
//
// Both come from the environment, which the sandboxed command does not get:
//   POIMEN_SRT_DENIALS     the file the refused hosts are appended to, one JSON object per line
//   POIMEN_SRT_USER_HOSTS  the config.json whose `sandbox.hosts` are reached too (profile `worktree` only)
import { SandboxManager } from "@anthropic-ai/sandbox-runtime";
import { asker, tunnel } from "./denials.mjs";

const ask = asker(process.env, (host) => tunnel(SandboxManager, host));
delete process.env.POIMEN_SRT_DENIALS;
delete process.env.POIMEN_SRT_USER_HOSTS;

const initialize = SandboxManager.initialize;
SandboxManager.initialize = (config, _ask, ...rest) => initialize(config, ask, ...rest);

// After the patch: the command line starts on import.
await import("@anthropic-ai/sandbox-runtime/dist/cli.js");
