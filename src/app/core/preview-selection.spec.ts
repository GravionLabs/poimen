import { describe, expect, it } from "vitest";
import { PreviewSelections } from "./preview-selection";

describe("PreviewSelections", () => {
  it("remembers the selection of a file and forgets it when it is cleared", () => {
    const selections = new PreviewSelections();
    selections.set("/a.rs", "fn main() {}");
    expect(selections.of("/a.rs")).toBe("fn main() {}");
    expect(selections.of("/b.rs")).toBeNull();
    selections.set("/a.rs", "");
    expect(selections.of("/a.rs")).toBeNull();
  });

  it("has none for no file", () => {
    expect(new PreviewSelections().of(null)).toBeNull();
  });
});
