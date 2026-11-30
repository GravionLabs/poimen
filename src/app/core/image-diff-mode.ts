/** How the Changes tab compares the two versions of a changed image (#1332). */
export type ImageDiffMode = "split" | "swipe" | "onion";

export const IMAGE_DIFF_MODES: readonly ImageDiffMode[] = ["split", "swipe", "onion"];

/** The stored mode; `undefined` for anything else. */
export function parseImageDiffMode(value: unknown): ImageDiffMode | undefined {
  return IMAGE_DIFF_MODES.find((mode) => mode === value);
}
