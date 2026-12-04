import { agentMonogram, agentName, derivedMonogram } from "./backend";
import { modelInfo } from "./model-tier";
import { plainText } from "./plain-text";
import type { Terminal } from "./snapshot";
import { agentBadge, type IconName } from "../ui/icon/icon";

/**
 * The kind of what runs in a pane: the hook agent's (#1314). A program's own status (OSC 7501)
 * names itself in `agent`, but the pane still runs a shell.
 */
function paneKind(pane: Terminal | undefined): string | undefined {
  return pane?.hook_agent?.trim() || undefined;
}

/**
 * The agents with a glyph of their own in the sidebar pane rows (#1432): a neutral Lucide icon,
 * never a vendor logo. `name` is the display name of a harness that `agentName` does not know.
 */
const KNOWN_AGENTS: Readonly<Record<string, { glyph: IconName; name?: string }>> = {
  claude: { glyph: "agentClaude" },
  copilot: { glyph: "agentCopilot" },
  opencode: { glyph: "agentOpencode", name: "OpenCode" },
  codex: { glyph: "agentCodex", name: "Codex" },
};

function knownAgent(kind: string) {
  return Object.hasOwn(KNOWN_AGENTS, kind) ? KNOWN_AGENTS[kind] : undefined;
}

/**
 * The icon of a sidebar pane row (#1432): the glyph of a known agent, else `paneKindIcon`.
 */
export function paneRowIcon(pane: Terminal | undefined): IconName {
  const kind = paneKind(pane);
  return (kind && knownAgent(kind)?.glyph) || paneKindIcon(pane);
}

/**
 * The icon of what runs in a pane (#1215): the shell icon for a shell, the monogram badge of a
 * known agent kind, a monogram derived from the name for a harness without one, the generic agent icon for a kind with no usable name.
 */
export function paneKindIcon(pane: Terminal | undefined): IconName {
  const kind = paneKind(pane);
  if (!kind) return "terminal";
  const mono = agentMonogram(kind) ?? derivedMonogram(agentName(kind));
  return mono === "?" ? "agent" : agentBadge(mono);
}

/**
 * The tooltip and accessible name of a pane's kind icon: the agent, for a shell the title its
 * program reports or "Terminal", and the mode when read-only.
 */
export function paneKindLabel(pane: Terminal | undefined, readOnly: boolean): string {
  const kind = paneKind(pane);
  const name = kind
    ? (knownAgent(kind)?.name ?? agentName(kind))
    : plainText(pane?.agent_title) || "Terminal";
  const model = kind ? modelInfo(pane?.model) : undefined;
  const parts = [
    name,
    ...(model ? [model.name, model.tierName] : []),
    ...(readOnly ? ["Read-only"] : []),
  ];
  return parts.join(" · ");
}

/** The tier of the model of an agent pane (#1397); a shell and an unknown model have none. */
export function paneModelTier(pane: Terminal | undefined) {
  return paneKind(pane) ? modelInfo(pane?.model)?.tier : undefined;
}
