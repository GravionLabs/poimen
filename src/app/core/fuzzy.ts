/** A fuzzy match: the score (higher is better) and the matched character indexes of the text. */
export interface FuzzyMatch {
  score: number;
  positions: number[];
}

/** More than characters and positions can add up to, so that the kind of match ranks first. */
const TIER = 1000;

/**
 * Fuzzy match of `query` against `text`: every query character must occur in order (case
 * insensitive). Returns the score and the matched positions or `null` for no match. A prefix of
 * the text or of a word ranks above runs that all start a word, and those above scattered
 * characters. Within one kind, consecutive characters, characters at the start of a word and
 * earlier matches score higher.
 * The console ranks the same way (`poimen-console/src/tui/fuzzy.rs`); change them together.
 */
export function fuzzyMatch(query: string, text: string): FuzzyMatch | null {
  const q = query.toLowerCase().replace(/\s+/g, "");
  const t = text.toLowerCase();
  if (q === "") return { score: 0, positions: [] };
  const tier = (m: FuzzyMatch, n: number) => ({ ...m, score: m.score + n * TIER });
  const prefix = wordPrefix(q, t);
  if (prefix !== null) return tier(prefix, 2);
  const words = align(q, t, true);
  return words !== null ? tier(words, 1) : align(q, t, false);
}

const wordStart = (t: string, at: number) => at === 0 || /[^a-z0-9]/.test(t[at - 1]);

/** What one matched character adds to the score, aside from following the previous one. */
const worth = (t: string, at: number) => 1 + (wordStart(t, at) ? 3 : 0) - Math.min(at, 20) / 20;

/** The whole query in one piece at the first word that starts with it. */
function wordPrefix(q: string, t: string): FuzzyMatch | null {
  let at = t.indexOf(q);
  while (at !== -1 && !wordStart(t, at)) at = t.indexOf(q, at + 1);
  if (at === -1) return null;
  const positions = Array.from({ length: q.length }, (_, i) => at + i);
  const score = positions.reduce((sum, p) => sum + worth(t, p), 5 * (q.length - 1));
  return { score, positions };
}

interface Cell {
  score: number;
  /** Where the previous query character is. */
  from: number;
}

/** The best scoring alignment; with `wordsOnly`, every run of characters starts a word. */
function align(q: string, t: string, wordsOnly: boolean): FuzzyMatch | null {
  // `rows[i][at]`: the best alignment that has `q[i]` at `at`.
  const rows: (Cell | undefined)[][] = [];
  for (let i = 0; i < q.length; i++) {
    const previous = rows.at(-1);
    const row = new Array<Cell | undefined>(t.length);
    // The best of the previous row that leaves a gap before `at`.
    let gap: Cell | undefined;
    for (let at = 0; at < t.length; at++) {
      const left = previous?.[at - 2];
      if (left && (!gap || left.score > gap.score)) gap = { score: left.score, from: at - 2 };
      if (t[at] !== q[i]) continue;
      const mayStart = !wordsOnly || wordStart(t, at);
      let best: Cell | undefined;
      if (!previous) {
        if (mayStart) best = { score: 0, from: 0 };
      } else {
        const next = previous[at - 1];
        if (next) best = { score: next.score + 5, from: at - 1 };
        if (mayStart && gap && (!best || gap.score > best.score)) best = gap;
      }
      if (best) row[at] = { score: best.score + worth(t, at), from: best.from };
    }
    rows.push(row);
  }
  let end = -1;
  const last = rows[rows.length - 1];
  for (let at = 0; at < t.length; at++) {
    const cell = last[at];
    if (cell && (end === -1 || cell.score > last[end]!.score)) end = at;
  }
  if (end === -1) return null;
  const score = last[end]!.score;
  const positions = new Array<number>(q.length);
  for (let i = q.length - 1, at = end; i >= 0; at = rows[i][at]!.from, i--) positions[i] = at;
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
