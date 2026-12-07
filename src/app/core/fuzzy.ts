/** A fuzzy match: the score (higher is better) and the matched character indexes of the text. */
export interface FuzzyMatch {
  score: number;
  positions: number[];
}

/**
 * Fuzzy match of `query` against `text`: every query character must occur in order (case
 * insensitive). Returns the score and the matched positions or `null` for no match. Consecutive
 * characters and characters at the start of a word score higher, and so do earlier matches.
 * The console ranks the same way (`poimen-console/src/tui/fuzzy.rs`); change them together.
 */
export function fuzzyMatch(query: string, text: string): FuzzyMatch | null {
  const q = query.toLowerCase().replace(/\s+/g, "");
  const t = text.toLowerCase();
  const first = align(q, t, false);
  if (first === null) return null;
  // Taking the first occurrence can miss the word starts (`dl`: the `l` of `deliver-log`).
  const words = align(q, t, true);
  return words !== null && words.score > first.score ? words : first;
}

/**
 * One alignment: each character at its next occurrence, or, with `preferWords`, at its next word
 * start when it cannot follow the previous one directly.
 */
function align(q: string, t: string, preferWords: boolean): FuzzyMatch | null {
  const wordStart = (at: number) => at === 0 || /[^a-z0-9]/.test(t[at - 1]);
  let score = 0;
  let from = 0;
  let previous = -2;
  const positions: number[] = [];
  for (const ch of q) {
    let at = t.indexOf(ch, from);
    if (at === -1) return null;
    if (preferWords && at !== previous + 1) {
      let word = at;
      while (word !== -1 && !wordStart(word)) word = t.indexOf(ch, word + 1);
      if (word !== -1) at = word;
    }
    score += 1 + (at === previous + 1 ? 5 : 0) + (wordStart(at) ? 3 : 0) - Math.min(at, 20) / 20;
    positions.push(at);
    previous = at;
    from = at + ch.length;
  }
  return { score, positions };
}

/** The score of {@link fuzzyMatch}, or `null` for no match. */
export function fuzzyScore(query: string, text: string): number | null {
  return fuzzyMatch(query, text)?.score ?? null;
}

/** The items that match `query`, best first; the input order breaks ties and rules an empty query. */
export function fuzzyFilter<T>(items: readonly T[], query: string, text: (item: T) => string): T[] {
  return items
    .map((item, index) => ({ item, index, score: fuzzyScore(query, text(item)) }))
    .filter((r): r is { item: T; index: number; score: number } => r.score !== null)
    .sort((a, b) => b.score - a.score || a.index - b.index)
    .map((r) => r.item);
}

/** Like {@link fuzzyFilter}, with the matched positions of each item's text. */
export function fuzzyRank<T>(
  items: readonly T[],
  query: string,
  text: (item: T) => string,
): { item: T; positions: number[] }[] {
  return items
    .flatMap((item, index) => {
      const m = fuzzyMatch(query, text(item));
      return m ? [{ item, index, score: m.score, positions: m.positions }] : [];
    })
    .sort((a, b) => b.score - a.score || a.index - b.index)
    .map(({ item, positions }) => ({ item, positions }));
}
