/** `blocked` or `done`: the agent transitions that can play a sound (#724). */
export type SoundKind = "blocked" | "done";

/** One entry of `sounds`: off, the built-in tone, or the path of an audio file. */
export type SoundSetting = boolean | string;

export interface SoundSettings {
  blocked: SoundSetting;
  done: SoundSetting;
}

function parseSound(v: unknown): SoundSetting {
  return v === true || (typeof v === "string" && v.trim() !== "") ? v : false;
}

export function parseSounds(v: unknown): SoundSettings {
  const r = v && typeof v === "object" ? (v as Record<string, unknown>) : {};
  return { blocked: parseSound(r["blocked"]), done: parseSound(r["done"]) };
}
