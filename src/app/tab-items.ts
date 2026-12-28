import { DestroyRef, computed, inject, signal, type Signal } from "@angular/core";
import { tabMarks } from "./core/agent-priority";
import { Attention } from "./core/attention";
import { ClaudeLimits } from "./core/claude-limits";
import { EditorTabs, tabPaneId, withKindIcons } from "./core/editor-tabs";
import { paneKindIcon } from "./core/pane-kind";
import { PaneTabs } from "./core/pane-tabs";
import { SettingsStore } from "./core/settings";
import { withMachine } from "./core/snapshot";
import { SpacesStore } from "./core/spaces-store";
import { injectGithubTab } from "./github/github-tab";
import { hostNote, paneHeader, paneViewItem, specialTabItem } from "./tab-bar-special";
import type { TabBarItem } from "./ui/helix-candidates/tab-bar/tab-bar";

/** The tab bar items of each editor group, by group id (call in an injection context). */
export function injectTabItems(): Signal<ReadonlyMap<number, TabBarItem[]>> {
  const store = inject(SpacesStore);
  const editor = inject(EditorTabs);
  const prefs = inject(SettingsStore);
  const attention = inject(Attention);
  const limits = inject(ClaudeLimits);
  const paneTabs = inject(PaneTabs);
  const github = injectGithubTab();
  /** The clock of the silent marks on tabs; ticks once a minute. */
  const clock = signal(Date.now());
  const timer = setInterval(() => clock.set(Date.now()), 60_000);
  inject(DestroyRef).onDestroy(() => clearInterval(timer));
  const items = computed(() => {
    const snap = store.all();
    store.panes();
    const roots = prefs.settings().sourceRoots;
    const ringing = attention.attention();
    const unread = attention.unread();
    return new Map(
      editor.groups().map((group) => [
        group.id,
        group.tabs.map((tab): TabBarItem => {
          const special = specialTabItem(tab.paneId, snap.spaces, editor, roots, github);
          if (special) return { ...special, preview: !tab.pinned };
          const paneId = tabPaneId(tab.paneId) ?? tab.paneId;
          const pane = paneTabs.pane(paneId);
          const header = paneHeader(snap, pane, paneId);
          const view = paneViewItem(tab.paneId, header, editor);
          if (view) return view;
          const base = `${withMachine(header.title, pane?.machine)}${tab.pinned ? "" : " (preview)"}`;
          return {
            id: tab.paneId,
            label: header.label,
            group: header.group,
            preview: !tab.pinned,
            attention: ringing.has(tab.paneId),
            unread: unread.has(tab.paneId),
            note: hostNote(pane),
            title: tabMarks(base, pane, clock(), limits),
          };
        }),
      ]),
    );
  });
  return computed(() => withKindIcons(items(), (id) => paneKindIcon(paneTabs.pane(id))));
}
