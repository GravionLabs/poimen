/** What choosing the default agent writes (ADR 0022, step `agent`); pure. */
import type { LayoutNode, NamedLayout } from "../core/named-layouts";
import type { Settings } from "../core/settings";
import { isDefaultTemplate, type SpaceTemplate } from "../core/space-templates";

/** Answer of the `setup_agents` command. */
export interface SetupAgents {
  /** The installed agents the first start seeds, detected as `seed_space_defaults` does. */
  agents: string[];
  /** Whether `spaces.layout` is a seeded one. */
  seeded: boolean;
  /** Per installed agent, the `spaces.layout` (config JSON) seeded with it first. */
  layouts: Record<string, Record<string, unknown>>;
}

const isRecord = (v: unknown): v is Record<string, unknown> =>
  typeof v === "object" && v !== null && !Array.isArray(v);

export function parseSetupAgents(raw: unknown): SetupAgents | null {
  if (!isRecord(raw) || !Array.isArray(raw["agents"]) || !isRecord(raw["layouts"])) return null;
  const layouts = Object.fromEntries(
    Object.entries(raw["layouts"]).filter((e): e is [string, Record<string, unknown>] =>
      isRecord(e[1]),
    ),
  );
  return {
    agents: raw["agents"].filter((a): a is string => typeof a === "string"),
    seeded: raw["seeded"] === true,
    layouts,
  };
}

/** `templates` with `agent` in the default template, adding one when there is none; `null`: no change. */
export function withDefaultAgent(
  templates: readonly SpaceTemplate[],
  agent: string,
): SpaceTemplate[] | null {
  const current = templates.find(isDefaultTemplate);
  if (current?.agent === agent) return null;
  if (current) {
    // The model belonged to the previous harness.
    return templates.map((t) => (t === current ? { ...t, agent, model: null } : t));
  }
  const names = new Set(templates.map((t) => t.name));
  let name = "default";
  for (let n = 2; names.has(name); n++) name = `default-${n}`;
  return [...templates, { name, dir: null, remote: null, agent, model: null, layout: null }];
}

function firstCommand(node: LayoutNode | undefined): string | null {
  if (!node) return null;
  return node.kind === "terminal" ? node.command : firstCommand(node.children[0]);
}

/** The layout of `layouts[]` the default template resolves to, if it is one (`layout_for`). */
function namedLayout(settings: Pick<Settings, "spaceTemplates" | "layouts">): NamedLayout | null {
  const ref = settings.spaceTemplates.find(isDefaultTemplate)?.layout;
  const named = (name: unknown) => settings.layouts.find((l) => l.name === name);
  return named(ref) ?? named("default") ?? null;
}

type LayoutSettings = Pick<Settings, "spaceTemplates" | "layouts" | "spacesLayout">;

/** Whether new spaces of the default template get `spaces.layout` and it is a seeded one. */
export function reseeds(settings: LayoutSettings, setup: SetupAgents): boolean {
  const ref = settings.spaceTemplates.find(isDefaultTemplate)?.layout;
  return typeof ref !== "object" || ref === null
    ? namedLayout(settings) === null && setup.seeded
    : false;
}

/**
 * The root command of a layout of the user's own, which decides what starts there instead of the
 * chosen agent; `null` when the choice takes effect.
 */
export function ownRootCommand(settings: LayoutSettings, setup: SetupAgents): string | null {
  if (reseeds(settings, setup)) return null;
  const inline = settings.spaceTemplates.find(isDefaultTemplate)?.layout;
  if (inline && typeof inline !== "string") return inline.panes[0]?.command ?? null;
  const named = namedLayout(settings);
  if (named) return firstCommand(named.tabs[0]?.root);
  return settings.spacesLayout?.panes[0]?.command ?? null;
}
