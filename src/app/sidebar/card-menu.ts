import { REPO_COLORS, derivedRepoColor, repoColorLabel, type RepoColors } from "../core/repo-color";
import type { SpaceActions } from "../core/space-actions";
import { splitId, type SpaceNode } from "../core/snapshot";
import type { UiState } from "../core/ui-state";
import { spaceContext } from "./spaces";
import type { MenuGroup } from "../ui/context-menu/menu-model";

export type SortMode = "manual" | "name" | "attention" | "recent";

/** The sort entries of the sidebar: the modes as radios, and "sort now". */
export function sortGroups(mode: SortMode): MenuGroup[] {
  const radio = (id: SortMode, label: string) => ({ id, label, checked: mode === id });
  return [
    {
      id: "modes",
      items: [
        radio("manual", "Manual"),
        radio("name", "By name"),
        radio("attention", "By attention"),
        radio("recent", "Most recent"),
      ],
    },
    { id: "now", items: [{ id: "now", label: "Sort alphabetically now" }] },
  ];
}

/** The id of the "Change color…" entry; `Sidebar` answers it with {@link colorGroups}. */
export const CHANGE_COLOR = "change-color";

/** The colors of a repository as radios: the derived one first, then the palette (#1433). */
export function colorGroups(commonDir: string, chosen: RepoColors): MenuGroup[] {
  const own = Object.hasOwn(chosen, commonDir) ? chosen[commonDir] : null;
  const automatic = repoColorLabel(derivedRepoColor(commonDir));
  return [
    {
      id: "automatic",
      items: [{ id: "auto", label: `Automatic (${automatic})`, checked: own === null }],
    },
    {
      id: "palette",
      items: REPO_COLORS.map((c) => ({ id: c, label: repoColorLabel(c), checked: own === c })),
    },
  ];
}

/**
 * The entries the card header gave up as buttons (#1075): configure (not for a machine), copy path,
 * the details line, and the sort entries in their groups.
 */
export function cardMenuGroups(id: string, ctx: CardMenuContext): MenuGroup[] {
  const { sort, ui } = ctx;
  return [
    {
      id: "card",
      items: [
        ...(splitId(id).machine === undefined
          ? [{ id: "configure-space", label: "Configure space..." }]
          : []),
        ...(ctx.dir(id) ? [{ id: "copy-path", label: "Copy path" }] : []),
        ...(ctx.repo(id) ? [{ id: CHANGE_COLOR, label: "Change color…" }] : []),
        {
          id: "toggle-details",
          label: ui.hiddenDetails().includes(id) ? "Show details" : "Hide details",
        },
      ],
    },
    ...sortGroups(sort()).map((g, i) => ({
      ...g,
      id: "sort-" + g.id,
      label: i === 0 ? "Sort spaces" : null,
      items: g.items.map((item) => ({ ...item, id: "sort:" + item.id })),
    })),
  ];
}

/** What the card menu needs from the sidebar. */
export interface CardMenuContext {
  ui: Pick<UiState, "hiddenDetails" | "setDetailsHidden">;
  sort: () => SortMode;
  dir: (id: string) => string | undefined;
  /** The git common dir of the space; `undefined` outside git. */
  repo: (id: string) => string | undefined;
  configure: (id: string) => void;
  chooseSort: (mode: string) => void;
}

/** Runs a picked id of {@link cardMenuGroups}; `false` for an id of the built-in menu. */
export function runCardEntry(
  picked: string,
  id: string,
  ctx: CardMenuContext,
  toast: Pick<SpaceActions, "notify" | "fail"> | null = null,
): boolean {
  const entry = cardEntry(picked);
  if (entry === null) return false;
  if (entry.kind === "sort") ctx.chooseSort(entry.mode);
  else if (entry.kind === "configure") ctx.configure(id);
  else if (entry.kind === "details")
    ctx.ui.setDetailsHidden(id, !ctx.ui.hiddenDetails().includes(id));
  else copyText(ctx.dir(id), toast);
  return true;
}

export type CardEntry = { kind: "sort"; mode: string } | { kind: "configure" | "details" | "path" };

/** What a picked id of {@link cardMenuGroups} stands for; `null` for an id of the built-in menu. */
export function cardEntry(id: string): CardEntry | null {
  if (id.startsWith("sort:")) return { kind: "sort", mode: id.slice(5) };
  const kinds: Record<string, "configure" | "details" | "path"> = {
    "configure-space": "configure",
    "toggle-details": "details",
    "copy-path": "path",
  };
  const kind = kinds[id];
  return kind ? { kind } : null;
}

/** Puts `text` on the clipboard; nothing for an empty text. */
export function copyText(
  text: string | undefined,
  toast: Pick<SpaceActions, "notify" | "fail"> | null = null,
): void {
  if (!text) return;
  void Promise.resolve(navigator.clipboard?.writeText(text)).then(
    () => toast?.notify(`Copied ${text}`, "success"),
    (e: unknown) => toast?.fail(`Cannot copy: ${String(e)}`),
  );
}

/** The git common dir of the space `id` among `spaces`; `undefined` outside git. */
export function spaceCommonDir(spaces: SpaceNode[], id: string): string | undefined {
  return spaces.find((s) => s.workspace.space_id === id)?.repo?.common_dir;
}

/** The directory of the space `id` among `spaces`; `undefined` when it has none. */
export function spaceDirOf(spaces: SpaceNode[], id: string): string | undefined {
  const space = spaces.find((s) => s.workspace.space_id === id);
  return space && spaceContext(space, false).dir;
}
