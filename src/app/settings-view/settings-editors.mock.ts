import { readFileSync } from "node:fs";
import type { Type } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { AccountsEditor } from "./accounts-editor";
import { AppearanceSettings } from "./appearance-settings";
import { BackendSettings } from "./backend-settings";
import { GeneralSettings } from "./general-settings";
import { BoardLaneRemoveDialog } from "./board-lane-remove-dialog";
import { BoardLanesEditor } from "./board-lanes-editor";
import { DevicesSettings } from "./devices-settings";
import { LayoutTabsEditor } from "./layout-tabs-editor";
import { LayoutsEditor } from "./layouts-editor";
import { PaletteEditor } from "./palette-editor";
import { SchedulesEditor } from "./schedules-editor";
import { SettingsImportPanel } from "./settings-import-panel";
import { ShortcutsEditor } from "./shortcuts-editor";
import { NotificationsPage } from "./notifications-page";
import { RepoGroupsEditor } from "./repo-groups-editor";
import { SandboxHostsPage } from "./sandbox-hosts-page";
import { SandboxProfilesPage } from "./sandbox-profiles-page";
import { SandboxSettings } from "./sandbox-settings";
import { SandboxSetupPage } from "./sandbox-setup-page";
import { SourceRootsEditor } from "./source-roots-editor";
import { SnippetsEditor } from "./snippets-editor";
import { SpaceTemplatesEditor } from "./space-templates-editor";
import { WorkspaceSettings } from "./workspace-settings";

/** The child pages of the settings view with their template file, for specs that render them. */
export const EDITORS: [Type<unknown>, string][] = [
  [AppearanceSettings, "appearance-settings"],
  [WorkspaceSettings, "workspace-settings"],
  [BackendSettings, "backend-settings"],
  [GeneralSettings, "general-settings"],
  [LayoutTabsEditor, "layout-tabs-editor"],
  [LayoutsEditor, "layouts-editor"],
  [SettingsImportPanel, "settings-import-panel"],
  [SpaceTemplatesEditor, "space-templates-editor"],
  [SnippetsEditor, "snippets-editor"],
  [RepoGroupsEditor, "repo-groups-editor"],
  [SourceRootsEditor, "source-roots-editor"],
  [BoardLanesEditor, "board-lanes-editor"],
  [BoardLaneRemoveDialog, "board-lane-remove-dialog"],
  [NotificationsPage, "notifications-page"],
  [PaletteEditor, "palette-editor"],
  [SchedulesEditor, "schedules-editor"],
  [AccountsEditor, "accounts-editor"],
  [DevicesSettings, "devices-settings"],
  [ShortcutsEditor, "shortcuts-editor"],
  [SandboxSettings, "sandbox-settings"],
  [SandboxSetupPage, "sandbox-setup-page"],
  [SandboxProfilesPage, "sandbox-profiles-page"],
  [SandboxHostsPage, "sandbox-hosts-page"],
];

/** The switch of the toggle item labelled `label`. */
export function toggleOf(host: HTMLElement, label: string): HTMLInputElement {
  return itemOf(host, label).querySelector<HTMLInputElement>('input[type="checkbox"]')!;
}

/** The row of the settings item labelled `label`. */
export function itemOf(host: HTMLElement, label: string): HTMLElement {
  return [...host.querySelectorAll<HTMLElement>(".hx-settings-item")].find(
    (item) => item.querySelector(".hx-field-label")?.textContent?.trim() === label,
  )!;
}

/** Gives every child page of the settings view its template file (the specs run without a compiler transform). */
export function overrideEditors(): void {
  for (const [component, name] of EDITORS) {
    TestBed.overrideComponent(component, {
      set: {
        templateUrl: undefined,
        styleUrl: undefined,
        styleUrls: undefined,
        template: readFileSync(`src/app/settings-view/${name}.html`, "utf8"),
      },
    });
  }
}
