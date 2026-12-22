import { orgRoot } from "./core/org-tab";
import { chatPane } from "./core/chat-tab-id";
import {
  changesDir,
  flowPane,
  paneEditorPane,
  previewPath,
  spaceOfTab,
  tabKind,
  type EditorTabs,
} from "./core/editor-tabs";
import {
  olderHost,
  olderHostNote,
  rowName,
  type Snapshot,
  type Space,
  type Terminal,
} from "./core/snapshot";
import { tabHeader } from "./core/tab-header";
import { SOURCE_PROVIDERS, type SourceRoot } from "./core/source-roots-model";
import type { GithubPage } from "./core/ui-state";
import { fileName } from "./file-preview/preview-model";
import type { GithubTab } from "./github/github-tab";
import type { TabBarItem } from "./ui/helix-candidates/tab-bar/tab-bar";

const GITHUB_PAGE_LABELS: Record<GithubPage, string> = {
  inbox: "Inbox",
  pulls: "Pull requests",
  issues: "Issues",
  milestones: "Milestones",
};

/**
 * The tab bar item of a tab that is no terminal (settings, GitHub, Runs, Scripts, space overview, changes,
 * file preview, titled by `previews`, see `previewTitlesOf`); `null` for a pane or a view of one (`paneViewItem`).
 */
export function specialTabItem(
  id: string,
  spaces: readonly Space[],
  editor?: Pick<EditorTabs, "previewTitles" | "unsaved">,
  roots: readonly SourceRoot[] = [],
  github?: GithubTab,
): TabBarItem | null {
  const kind = tabKind(id);
  if (kind === "settings") return { id, label: "Settings", title: "Settings" };
  if (kind === "github") {
    const group = github?.only() ? "Azure DevOps" : "GitHub";
    const label = GITHUB_PAGE_LABELS[github?.page() ?? "inbox"];
    return { id, label, group, title: `${group} ${label.toLowerCase()}` };
  }
  if (kind === "deliver") return { id, label: "Runs", title: "Agent runs" };
  if (kind === "scripts") return { id, label: "Scripts", title: "Agent scripts" };
  if (kind === "agents") return { id, label: "Agents", title: "Agent board" };
  if (kind === "board") return { id, label: "Board", title: "Space board" };
  const spaceOf = spaceOfTab(id);
  if (spaceOf !== null) {
    const name = spaces.find((w) => w.space_id === spaceOf)?.label ?? spaceOf;
    return { id, label: `Space: ${name}`, title: `Overview of space ${name}` };
  }
  const changesOf = changesDir(id);
  if (changesOf !== null) {
    const name = changesOf.split("/").filter(Boolean).pop() ?? changesOf;
    return { id, label: `Changes: ${name}`, title: `Changes of ${changesOf}` };
  }
  const orgOf = orgRoot(id);
  if (orgOf !== null) {
    const name = orgOf.split(/[\\/]/).filter(Boolean).pop() ?? orgOf;
    const provider = roots.find((r) => r.path === orgOf)?.provider;
    const label = SOURCE_PROVIDERS.find((p) => p.value === provider)?.label;
    return {
      id,
      label: `Organization: ${name}`,
      title: `Organization view of ${orgOf}${label ? ` (${label})` : ""}`,
    };
  }
  const previewOf = previewPath(id);
  if (previewOf !== null) {
    return {
      id,
      label: editor?.previewTitles().get(id) ?? fileName(previewOf),
      title: `Preview of ${previewOf}`,
      dirty: editor?.unsaved().has(id) ?? false,
    };
  }
  return null;
}

/**
 * The tab bar item of a flow, chat or pane editor tab, from the header of its pane; `null` for any other
 * tab.
 */
export function paneViewItem(
  id: string,
  header: { label: string; group?: string; title: string },
  editor?: Pick<EditorTabs, "unsaved">,
): TabBarItem | null {
  const { label, group, title } = header;
  if (flowPane(id) !== null) {
    return { id, label: `Flow: ${label}`, group, title: `Agent flow of ${title}` };
  }
  if (chatPane(id) !== null) {
    return { id, label: `Chat: ${label}`, group, title: `Chat of ${title}` };
  }
  if (paneEditorPane(id) !== null) {
    const dirty = editor?.unsaved().has(id) ?? false;
    return { id, label: `Editor: ${label}`, group, title: `Editor of ${title}`, dirty };
  }
  return null;
}

/** The note of a pane's tab while its terminal runs on an older host. */
export function hostNote(pane: Terminal | undefined): string | undefined {
  const host = olderHost(pane);
  return host ? olderHostNote(host) : undefined;
}

/** The header of the tab of `pane`: its space and its name, or `paneId` without a pane. */
export function paneHeader(
  snap: Pick<Snapshot, "spaces" | "tabs">,
  pane: Terminal | undefined,
  paneId: string,
): ReturnType<typeof tabHeader> {
  if (!pane) return tabHeader(undefined, paneId);
  const tabLabel = snap.tabs.find((t) => t.tab_id === pane.tab_id)?.label;
  const space = snap.spaces.find((w) => w.space_id === pane.space_id)?.label;
  return tabHeader(space, rowName(pane, tabLabel));
}
