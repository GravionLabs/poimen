import { describe, expect, it } from "vitest";
import {
  fileName,
  formatSize,
  isMarkdown,
  previewKind,
  previewNotice,
  previewTitles,
} from "./preview-model";

describe("isMarkdown", () => {
  it.each(["a.md", "docs/PLAN.MD", "x.markdown", "y.mdx"])("%s is Markdown", (path) => {
    expect(isMarkdown(path)).toBe(true);
  });

  it.each(["a.ts", "md", "a.md.bak", "README"])("%s is not", (path) => {
    expect(isMarkdown(path)).toBe(false);
  });
});

describe("fileName", () => {
  it("is the last part of a path with either separator", () => {
    expect(fileName("/a/b/c.md")).toBe("c.md");
    expect(fileName("C:\\a\\c.md")).toBe("c.md");
    expect(fileName("c.md")).toBe("c.md");
  });
});

describe("formatSize", () => {
  it("picks the unit", () => {
    expect(formatSize(12)).toBe("12 B");
    expect(formatSize(1536)).toBe("1.5 KiB");
    expect(formatSize(3 * 1024 * 1024)).toBe("3.0 MiB");
  });
});

describe("previewNotice", () => {
  it("names a binary file and a file over the limit, and is null for text", () => {
    expect(previewNotice({ state: "binary", size: 10 })).toContain("Binary file (10 B)");
    expect(previewNotice({ state: "too_large", size: 2 * 1024 * 1024 })).toContain(
      "Too large to preview (2.0 MiB, the limit is 1 MiB)",
    );
    expect(previewNotice({ state: "text", text: "x", size: 1 })).toBeNull();
  });
});

describe("previewKind", () => {
  it("tells the kind of a file by its extension", () => {
    expect(previewKind("/r/PLAN.md")).toBe("markdown");
    expect(previewKind("/r/main.RS")).toBe("text");
    expect(previewKind("/r/logo.svg")).toBe("image");
    expect(previewKind("/r/rows.csv")).toBe("data");
    expect(previewKind("/r/archive.zip")).toBe("other");
    expect(previewKind("/r/Makefile")).toBe("other");
  });
});

describe("previewTitles", () => {
  it("is the file name when no other open file has it", () => {
    const titles = previewTitles(["/r/a/PLAN.md", "/r/b/notes.md"]);
    expect(titles.get("/r/a/PLAN.md")).toBe("PLAN.md");
    expect(titles.get("/r/b/notes.md")).toBe("notes.md");
  });

  it("adds the parent directory to two files of the same name", () => {
    const titles = previewTitles(["/r/a/notes.md", "/r/b/notes.md", "/r/c.md"]);
    expect(titles.get("/r/a/notes.md")).toBe("a/notes.md");
    expect(titles.get("/r/b/notes.md")).toBe("b/notes.md");
    expect(titles.get("/r/c.md")).toBe("c.md");
  });

  it("goes further up until the titles differ", () => {
    const titles = previewTitles(["/x/src/app/a.ts", "/x/lib/app/a.ts"]);
    expect(titles.get("/x/src/app/a.ts")).toBe("src/app/a.ts");
    expect(titles.get("/x/lib/app/a.ts")).toBe("lib/app/a.ts");
  });

  it("handles Windows separators", () => {
    const titles = previewTitles(["C:\\a\\notes.md", "C:\\b\\notes.md"]);
    expect(titles.get("C:\\a\\notes.md")).toBe("a/notes.md");
  });
});
