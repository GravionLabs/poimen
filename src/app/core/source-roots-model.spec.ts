import { describe, expect, it } from "vitest";
import { parseSourceRoots, pathError, rootAt, tildePath, urlError } from "./source-roots-model";

const ROOT = { path: "~/src/acme", provider: "github", url: "https://github.com/acme" } as const;

describe("parseSourceRoots", () => {
  it("keeps valid entries and skips the rest", () => {
    expect(
      parseSourceRoots([ROOT, { path: "/x", provider: "gitlab", url: "u" }, "x", { path: 1 }]),
    ).toEqual([ROOT]);
    expect(parseSourceRoots(undefined)).toEqual([]);
  });
});

describe("urlError", () => {
  it("accepts the shape of each provider and the legacy Azure DevOps forms", () => {
    expect(urlError("github", "https://github.com/acme")).toBeNull();
    expect(urlError("azure-devops", "https://dev.azure.com/acme/FLEX%20Business")).toBeNull();
    expect(urlError("azure-devops", "https://acme.visualstudio.com/Shop")).toBeNull();
    expect(urlError("azure-devops", "git@ssh.dev.azure.com:v3/acme/Shop")).toBeNull();
  });

  it("rejects the other provider, a missing part and an empty URL", () => {
    expect(urlError("github", "https://github.com/acme/web")).toContain("https://github.com");
    expect(urlError("github", "https://dev.azure.com/acme/Shop")).not.toBeNull();
    expect(urlError("azure-devops", "https://dev.azure.com/acme")).not.toBeNull();
    expect(urlError("github", " ")).toBe("A URL is required");
  });
});

describe("pathError", () => {
  it("wants an absolute path or ~", () => {
    expect(pathError("~/src")).toBeNull();
    expect(pathError("~")).toBeNull();
    expect(pathError("/src")).toBeNull();
    expect(pathError("C:\\src")).toBeNull();
    expect(pathError("src")).not.toBeNull();
    expect(pathError("~acme")).not.toBeNull();
    expect(pathError("")).not.toBeNull();
  });
});

describe("rootAt", () => {
  it("finds the root whose path is the folder, with ~ resolved and no trailing slash", () => {
    expect(rootAt("/home/me/src/acme/", [ROOT], "/home/me")).toBe(ROOT);
    expect(rootAt("/home/me/src/acme/api", [ROOT], "/home/me")).toBeUndefined();
    expect(rootAt("/home/me/src/acme2", [ROOT], "/home/me")).toBeUndefined();
  });

  it("ignores case and separators on a Windows home", () => {
    const root = { ...ROOT, path: "C:\\Src\\Acme" };
    expect(rootAt("c:/src/acme", [root], "C:\\Users\\me")).toBe(root);
  });
});

describe("tildePath", () => {
  it("writes a path below the home as ~/…", () => {
    expect(tildePath("/home/me/src/acme", "/home/me")).toBe("~/src/acme");
    expect(tildePath("/home/me", "/home/me")).toBe("~");
    expect(tildePath("/home/meh/x", "/home/me")).toBe("/home/meh/x");
    expect(tildePath("/srv/x", null)).toBe("/srv/x");
  });
});
