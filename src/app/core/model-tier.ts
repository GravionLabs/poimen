/** The size category of a model (#1397): 3 large (Fable, Opus), 2 medium (Sonnet), 1 small (Haiku). */
export type ModelTier = 1 | 2 | 3;

const FAMILIES = {
  fable: { name: "Fable", tier: 3 },
  opus: { name: "Opus", tier: 3 },
  sonnet: { name: "Sonnet", tier: 2 },
  haiku: { name: "Haiku", tier: 1 },
} as const satisfies Record<string, { name: string; tier: ModelTier }>;

const TIER_WORDS: Readonly<Record<ModelTier, string>> = { 1: "small", 2: "medium", 3: "large" };

export interface ModelInfo {
  tier: ModelTier;
  /** `Opus 5.5`, or the family alone when the id has no version. */
  name: string;
  /** `large`, `medium` or `small`. */
  tierName: string;
}

/**
 * The family and tier of a model id (#1397), by family name only: tolerant of provider prefixes
 * (`anthropic.`, `us.anthropic.`), version suffixes (dates, `-v1:0`) and `[1m]`. A missing or
 * unknown model gives `undefined`; nothing is guessed.
 */
export function modelInfo(id: string | undefined): ModelInfo | undefined {
  if (!id) return undefined;
  const tokens = id
    .toLowerCase()
    .replace(/\[[^\]]*\]/g, "")
    .split(/[^a-z0-9]+/)
    .filter(Boolean);
  const at = tokens.findIndex((t) => Object.hasOwn(FAMILIES, t));
  if (at < 0) return undefined;
  const family = FAMILIES[tokens[at] as keyof typeof FAMILIES];
  const version = versionAround(tokens, at);
  return {
    tier: family.tier,
    name: version ? `${family.name} ${version}` : family.name,
    tierName: TIER_WORDS[family.tier],
  };
}

/** The tier of a model id, `undefined` when the model is missing or unknown. */
export function modelTier(id: string | undefined): ModelTier | undefined {
  return modelInfo(id)?.tier;
}

/** The version digits (at most two, `5.5`) after the family, else before it (`3-5-sonnet`). */
function versionAround(tokens: string[], at: number): string {
  const short = (t: string | undefined) => t !== undefined && /^\d{1,2}$/.test(t);
  const after: string[] = [];
  for (let i = at + 1; i < tokens.length && short(tokens[i]) && after.length < 2; i++) {
    after.push(tokens[i]);
  }
  if (after.length) return after.join(".");
  const before: string[] = [];
  for (let i = at - 1; i >= 0 && short(tokens[i]) && before.length < 2; i--) {
    before.unshift(tokens[i]);
  }
  return before.join(".");
}
