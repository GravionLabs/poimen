import { hxFuzzyMatch, hxFuzzyRank } from "@gravionlabs/helix-ui";

/** What Helix returns of a match: runs of matched characters, `end` exclusive. */
type Ranges = readonly { start: number; end: number }[];

const positionsOf = (ranges: Ranges): number[] =>
  ranges.flatMap(({ start, end }) => Array.from({ length: end - start }, (_, i) => start + i));

/** The matched character indexes of `text` (`hxFuzzyMatch`), or `null` for no match. */
export function fuzzyPositions(query: string, text: string): number[] | null {
  const match = hxFuzzyMatch(query, text);
  return match ? positionsOf(match.ranges) : null;
}

/**
 * `hxFuzzyRank` with the matched character indexes of each item's text.
 * The console ranks the same way (`poimen-console/src/tui/fuzzy.rs` and `palette/rank.rs`).
 */
export function fuzzyRankPositions<T>(
  items: readonly T[],
  query: string,
  text: (item: T) => string,
): { item: T; positions: number[] }[] {
  return hxFuzzyRank(items, query, text).map(({ item, ranges }) => ({
    item,
    positions: positionsOf(ranges),
  }));
}
