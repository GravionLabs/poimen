import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  inject,
  type TemplateRef,
  ViewChild,
} from "@angular/core";
import {
  type HxSettingsGroup,
  type HxSettingsPage,
  HxSettingsRegistry,
} from "@gravionlabs/helix-app";
import { SandboxHostsPage } from "./sandbox-hosts-page";
import { SandboxProfilesPage } from "./sandbox-profiles-page";
import { SandboxSetupPage } from "./sandbox-setup-page";

export const SANDBOX_GROUP: HxSettingsGroup = {
  id: "sandbox",
  title: "Sandbox",
  order: 250,
};

/** The templates of the pages. */
export interface SandboxTemplates {
  readonly setup: TemplateRef<unknown>;
  readonly profiles: TemplateRef<unknown>;
  readonly hosts: TemplateRef<unknown>;
}

/** The pages of the Sandbox group; the keywords are what the search finds of their templates. */
export function sandboxPages(templates: () => SandboxTemplates): HxSettingsPage[] {
  const pages: [keyof SandboxTemplates, string, boolean, readonly string[]][] = [
    [
      "setup",
      "Setup",
      false,
      [
        "Sandbox",
        "srt",
        "Set up sandbox",
        "Update",
        "Steps on this computer",
        "Check again",
        "User namespaces",
      ],
    ],
    [
      "profiles",
      "Profiles",
      true,
      ["Sandbox profile", "Default sandbox profile", "Task modes", "Agent scripts", "Workflows"],
    ],
    ["hosts", "Hosts", true, ["Sandbox hosts", "Your own hosts", "Refused", "Allow this host"]],
  ];
  return pages.map(([key, title, wide, keywords], order) => ({
    id: `sandbox-${key}`,
    group: SANDBOX_GROUP.id,
    title,
    order,
    wide,
    sections: () => [
      {
        id: `sandbox-${key}`,
        items: [
          {
            id: `sandbox-${key}`,
            kind: "custom",
            label: "",
            keywords,
            get template() {
              return templates()[key];
            },
          },
        ],
      },
    ],
  }));
}

/**
 * The Sandbox group of the settings view: registers its pages while it exists and holds their
 * templates. Renders nothing itself.
 */
@Component({
  selector: "app-sandbox-settings",
  imports: [SandboxHostsPage, SandboxProfilesPage, SandboxSetupPage],
  templateUrl: "./sandbox-settings.html",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class SandboxSettings {
  /** Static queries: helix reads the templates in the first change detection. */
  @ViewChild("setupPage", { static: true }) private setupTemplate!: TemplateRef<unknown>;
  @ViewChild("profilesPage", { static: true }) private profilesTemplate!: TemplateRef<unknown>;
  @ViewChild("hostsPage", { static: true }) private hostsTemplate!: TemplateRef<unknown>;

  constructor() {
    const registry = inject(HxSettingsRegistry);
    const pages = sandboxPages(() => ({
      setup: this.setupTemplate,
      profiles: this.profilesTemplate,
      hosts: this.hostsTemplate,
    }));
    const undo = [
      registry.registerGroup(SANDBOX_GROUP),
      ...pages.map((page) => registry.registerPage(page)),
    ];
    inject(DestroyRef).onDestroy(() => undo.reverse().forEach((remove) => remove()));
    // The block was a section of Backend > Agents.
    registry.retire("sandbox", "sandbox-setup");
  }
}
