import { describe, expect, it } from "vitest";
import { verifyFailed, verifyPhrase } from "./verify-state";

describe("verifyPhrase", () => {
  it.each([
    [{ status: "running" }, "verifying"],
    [{ status: "passed", exit_code: 0 }, "verify passed"],
    [{ status: "failed", exit_code: 3 }, "verify failed (exit 3)"],
    [{ status: "failed" }, "verify failed"],
    [{ status: "timed_out" }, "verify timed out"],
    [{ status: "returned", exit_code: 1 }, "verify failed, sent back"],
    [{ status: "new-status" }, undefined],
    [undefined, undefined],
  ])("words %o", (verify, phrase) => {
    expect(verifyPhrase(verify)).toBe(phrase);
  });
});

describe("verifyFailed", () => {
  it("is a verify that failed or timed out, nothing else", () => {
    const failed = ["running", "passed", "failed", "timed_out", "returned"].filter((status) =>
      verifyFailed({ status }),
    );
    expect(failed).toEqual(["failed", "timed_out"]);
    expect(verifyFailed(undefined)).toBe(false);
  });
});
