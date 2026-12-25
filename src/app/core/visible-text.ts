/**
 * What a reader cannot see or tell from something else: control and formatting characters (bidi
 * overrides, zero-width ones), line separators, letters that render as nothing, and spaces that
 * are not the plain one. Lines, tabs and the presentation selector of an emoji are ordinary text.
 */
const HIDDEN =
  /(?!\r\n)[\p{Cc}\p{Cf}\p{Zl}\p{Zp}\p{Zs}\p{Default_Ignorable_Code_Point}](?<![ \n\t]|\p{Emoji}\ufe0f)/gu;

/** Whether `visibleText` would escape something in `text`. */
export function hasHiddenCharacters(text: string): boolean {
  return text.search(HIDDEN) >= 0;
}

/**
 * `text` with every hidden character as a visible escape (`\u{202E}`), for text the user decides
 * on: unlike `plainText` it removes nothing, since what runs is the original.
 */
export function visibleText(text: string): string {
  return text.replace(HIDDEN, (c) => `\\u{${c.codePointAt(0)!.toString(16).toUpperCase()}}`);
}

/** Whether any text of `value`, also a nested one, holds such characters. */
export function holdsHiddenCharacters(value: unknown): boolean {
  if (typeof value === "string") return hasHiddenCharacters(value);
  return (
    typeof value === "object" && value !== null && Object.values(value).some(holdsHiddenCharacters)
  );
}
