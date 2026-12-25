// The words and the weight of the verify of a report (`Terminal.verify`).
import type { SessionLink } from "./session-link";

type Verify = SessionLink["verify"];

/** `verify passed`, `verify failed (exit 3)`, …; `undefined` without a verify or for an unknown status. */
export function verifyPhrase(verify: Verify): string | undefined {
  switch (verify?.status) {
    case "running":
      return "verifying";
    case "passed":
      return "verify passed";
    case "failed":
      return verify.exit_code === undefined
        ? "verify failed"
        : `verify failed (exit ${verify.exit_code})`;
    case "timed_out":
      return "verify timed out";
    case "returned":
      return "verify failed, sent back";
    default:
      return undefined;
  }
}

/** A verify that ended without passing: the finished work needs a look. */
export function verifyFailed(verify: Verify): boolean {
  return verify?.status === "failed" || verify?.status === "timed_out";
}
