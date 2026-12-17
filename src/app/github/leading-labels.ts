/**
 * The leading labels of an issue (`github.leadingLabels`, `leading_labels.rs`): the labels that lead
 * an issue row as a colored badge, in order. The user's list in `config.json`, replaced per
 * repository by the project file's; `github_leading_labels` resolves it for a directory.
 */
import { Injectable, inject, signal } from "@angular/core";
import { TauriBridge } from "../core/tauri";
import { isIconName, type IconName } from "../ui/icon/icon";

/** The badge colors of leading labels (`badge-<tone>` classes of `github-badges.css`). */
export const TONES = ["primary", "success", "warning", "danger", "accent", "neutral"] as const;
export type Tone = (typeof TONES)[number];

export interface LeadingLabel {
  name: string;
  tone: Tone;
  icon?: string;
}

/** An icon and tone for any label (`github.labelIcons`, `label_icons.rs`). */
export interface LabelIcon {
  label: string;
  icon?: string;
  tone?: Tone;
}

/** The icons of the GravionLabs levels and hold labels, for a label without a configured one. */
export const DEFAULT_LABEL_ICONS: Readonly<Record<string, IconName>> = {
  objective: "target",
  epic: "layers",
  feature: "puzzle",
  pbi: "bookmark",
  task: "squareCheck",
  bug: "bug",
  issue: "issue",
  interactive: "hand",
  "needs-decision": "circleHelp",
};

/** How a label is marked: its icon (null: none, or an unknown name) and its configured tone. */
export interface LabelMark {
  icon: IconName | null;
  tone: Tone | null;
}

/** The mark of a label: from its leading entry, else its `labelIcons` entry, else the default. */
export function labelMark(
  label: string,
  leading: readonly LeadingLabel[],
  icons: readonly LabelIcon[],
): LabelMark {
  const key = label.toLowerCase();
  const lead = leading.find((l) => l.name.toLowerCase() === key);
  const own = icons.find((l) => l.label.toLowerCase() === key);
  const fallback = Object.hasOwn(DEFAULT_LABEL_ICONS, key) ? DEFAULT_LABEL_ICONS[key] : null;
  const name = lead?.icon ?? own?.icon ?? fallback;
  return {
    icon: name && isIconName(name) ? name : null,
    tone: lead?.tone ?? own?.tone ?? null,
  };
}

/** The default list; `leading-labels.json` of `poimen-core` holds the same (a test compares). */
export const DEFAULT_LEADING_LABELS: readonly LeadingLabel[] = [
  { name: "objective", tone: "success" },
  { name: "epic", tone: "accent" },
  { name: "feature", tone: "warning" },
  { name: "pbi", tone: "primary" },
  { name: "task", tone: "primary" },
  { name: "bug", tone: "danger" },
  { name: "issue", tone: "neutral" },
];

/** The leading label of an issue: the first entry of `list` (in list order) among its labels. */
export function leadingLabel(
  labels: readonly string[],
  list: readonly LeadingLabel[],
): LeadingLabel | null {
  const have = new Set(labels.map((l) => l.toLowerCase()));
  return list.find((l) => have.has(l.name.toLowerCase())) ?? null;
}

/** The label suggested for a sub-issue: the entry after the parent's in `list`, else none. */
export function childLabel(parent: string | null, list: readonly LeadingLabel[]): string | null {
  if (parent === null) return null;
  const at = list.findIndex((l) => l.name.toLowerCase() === parent.toLowerCase());
  return at >= 0 ? (list[at + 1]?.name ?? null) : null;
}

/** The list per repository directory, the defaults until `load` answered. */
@Injectable({ providedIn: "root" })
export class LeadingLabels {
  private readonly bridge = inject(TauriBridge);
  private readonly byDir = signal<ReadonlyMap<string, readonly LeadingLabel[]>>(new Map());

  private readonly icons = signal<ReadonlyMap<string, readonly LabelIcon[]>>(new Map());

  /** The mark of a label in the repository at `dir`. */
  mark(dir: string, label: string): LabelMark {
    return labelMark(label, this.of(dir), this.icons().get(dir) ?? []);
  }

  /** The list of the repository at `dir`. */
  of(dir: string): readonly LeadingLabel[] {
    return this.byDir().get(dir) ?? DEFAULT_LEADING_LABELS;
  }

  /** Reads the list of `dir` again (the project file may have changed); the defaults on failure. */
  async load(dir: string): Promise<readonly LeadingLabel[]> {
    void this.bridge
      .invoke<LabelIcon[]>("github_label_icons", { dir })
      .catch(() => [])
      .then((l) => this.icons.update((m) => new Map(m).set(dir, l ?? [])));
    const list = await this.bridge
      .invoke<LeadingLabel[]>("github_leading_labels", { dir })
      .then((l) => l ?? DEFAULT_LEADING_LABELS)
      .catch(() => DEFAULT_LEADING_LABELS);
    this.byDir.update((m) => new Map(m).set(dir, list));
    return list;
  }
}
