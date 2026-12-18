import { describe, expect, it } from "vitest";
import table from "../../../scripts/srt/host-entries.json";
import { checkHost } from "./sandbox-hosts";

describe("checkHost", () => {
  it("gives the stored form of every valid entry of the shared table", () => {
    for (const [entry, canonical] of table.valid) {
      expect(checkHost(entry!), entry).toEqual({ host: canonical });
    }
  });

  it("refuses every invalid entry of the shared table with a reason", () => {
    for (const entry of table.invalid) {
      const got = checkHost(entry);
      expect(got.host, entry).toBeUndefined();
      expect(got.reason, entry).toBeTruthy();
    }
  });

  it.each([
    ["127.0.0.1", "IP address"],
    ["localhost", "localhost"],
    ["nexus", "needs a dot"],
    ["a.example.com:0", "port"],
    ["*.com", "wildcard needs two labels"],
    ["*", "wildcard needs two labels"],
  ])("says why %s is refused", (entry, reason) => {
    expect(checkHost(entry).reason).toContain(reason);
  });
});
