import { describe, expect, it } from "vitest";
import {
  lineMenuGroups,
  pathAtLines,
  remoteLink,
  remoteUrl,
  type RemoteSource,
} from "./remote-url";

const pushed: RemoteSource = {
  base: "https://github.com/o/r",
  sha: "abc123",
  path: "src/a b.ts",
  text: "one\ntwo\nthree",
};

describe("remoteUrl", () => {
  it("pins the sha, not the branch, with a line", () => {
    expect(remoteUrl(pushed, 2, 2)).toBe("https://github.com/o/r/blob/abc123/src/a%20b.ts#L2");
  });

  it("writes a range", () => {
    expect(remoteUrl(pushed, 2, 3)).toBe("https://github.com/o/r/blob/abc123/src/a%20b.ts#L2-L3");
  });

  it("uses the path of a renamed file in the pushed commit", () => {
    expect(remoteUrl({ ...pushed, path: "old/name.ts" }, 1, 1)).toContain(
      "/blob/abc123/old/name.ts",
    );
  });

  it("has no URL without an upstream", () => {
    expect(remoteUrl({ base: pushed.base, sha: null, path: null }, 1, 1)).toBeNull();
  });
});

describe("remoteLink", () => {
  const same = ["one", "two", "three"];

  it("links lines equal to the pushed ones", () => {
    expect(remoteLink(pushed, same, 1, 2)).toEqual({
      url: expect.stringContaining("#L1-L2"),
    });
  });

  it("gives a reason without an upstream", () => {
    expect(remoteLink({ ...pushed, sha: null, path: null, text: null }, same, 1, 1)).toEqual({
      reason: "The branch has no upstream",
    });
  });

  it("gives a reason for another forge", () => {
    expect(remoteLink({ ...pushed, base: null }, same, 1, 1)).toHaveProperty("reason");
  });

  it("gives a reason for a file that is not pushed", () => {
    expect(remoteLink({ ...pushed, text: null }, same, 1, 1)).toEqual({
      reason: "The file is not in a pushed commit",
    });
  });

  it("gives a reason when the selected lines differ, and links lines that did not", () => {
    const edited = ["one", "TWO", "three"];
    expect(remoteLink(pushed, edited, 2, 2)).toEqual({
      reason: "The lines differ from the pushed commit",
    });
    expect(remoteLink(pushed, edited, 3, 3)).toHaveProperty("url");
  });

  it("waits while the upstream is read", () => {
    expect(remoteLink(null, same, 1, 1)).toHaveProperty("reason");
  });
});

describe("the menu", () => {
  it("disables the remote entry with the reason", () => {
    const [group] = lineMenuGroups(true, {
      reason: "The branch has no upstream",
    });
    expect(group.items.map((i) => [i.id, i.disabled])).toEqual([
      ["path", undefined],
      ["relative", false],
      ["remote", "The branch has no upstream"],
    ]);
  });

  it("copies only the full path outside a repository", () => {
    const [group] = lineMenuGroups(false, { reason: "x" });
    expect(group.items[1].disabled).toBe("Not in a git repository");
    expect(group.items[2].disabled).toBe("Not in a git repository");
  });

  it("names a line or a range", () => {
    expect(pathAtLines("a.ts", 4, 4)).toBe("a.ts:4");
    expect(pathAtLines("a.ts", 4, 6)).toBe("a.ts:4-6");
  });
});
