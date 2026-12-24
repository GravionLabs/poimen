import { describe, expect, it } from "vitest";
import { hasHiddenCharacters, visibleText } from "./visible-text";

describe("visibleText", () => {
  it.each([
    ["a bidirectional override", "a\u202eb", "a\\u{202E}b"],
    ["an isolate", "a\u2066b\u2069", "a\\u{2066}b\\u{2069}"],
    ["a zero-width space", "rm\u200b -rf", "rm\\u{200B} -rf"],
    ["a control character", "a\u001b[8mb", "a\\u{1B}[8mb"],
    ["a carriage return within a line", "good\rbad", "good\\u{D}bad"],
    ["a no-break space", "a\u00a0b", "a\\u{A0}b"],
    ["a line separator", "a\u2028b", "a\\u{2028}b"],
    ["a filler letter that shows nothing", "a\u3164b", "a\\u{3164}b"],
    ["a tag character", "a\u{e0041}b", "a\\u{E0041}b"],
  ])("escapes %s", (_, text, shown) => {
    expect(visibleText(text)).toBe(shown);
    expect(hasHiddenCharacters(text)).toBe(true);
  });

  it.each([
    ["lines and tabs", "a\n\tb\r\nc"],
    ["letters of other scripts", "größe 日本語 שלום"],
    ["an emoji with its presentation selector", "⚠️ careful"],
  ])("keeps %s", (_, text) => {
    expect(visibleText(text)).toBe(text);
    expect(hasHiddenCharacters(text)).toBe(false);
  });
});
