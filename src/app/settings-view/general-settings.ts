import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  inject,
  type TemplateRef,
  ViewChild,
} from "@angular/core";
import {
  HX_SETTINGS_GROUP_GENERAL,
  HxSettingsRegistry,
  type HxSettingsPage,
} from "@gravionlabs/helix-desktop";
import { HxMessage } from "@gravionlabs/helix-ui";
import { SettingsTransfer } from "../core/settings-transfer";
import { Onboarding } from "../onboarding/onboarding";
import { SettingsImportPanel } from "./settings-import-panel";

/** What the items of the General pages read and call. */
export interface GeneralValues {
  readonly busy: () => boolean;
  readonly exportSettings: () => Promise<void>;
  readonly importSettings: () => Promise<void>;
  readonly openSetup: () => void;
}

/**
 * The poimen pages of helix's General group. `importPlan` renders the outcome of an export or import
 * and the confirmation of a pending import.
 */
export function generalPages(
  importPlan: () => TemplateRef<unknown>,
  values: GeneralValues,
): HxSettingsPage[] {
  const sections = [
    {
      id: "transfer",
      title: "Export & import",
      description:
        "Settings of config.json as a JSON file, for another machine or a backup. Trusted " +
        "projects are per machine and never exported or imported.",
      items: [
        {
          id: "export-settings",
          kind: "action" as const,
          label: "Export settings",
          buttonLabel: "Export settings…",
          severity: "secondary" as const,
          disabled: values.busy,
          run: values.exportSettings,
        },
        {
          id: "import-settings",
          kind: "action" as const,
          label: "Import settings",
          buttonLabel: "Import settings…",
          severity: "secondary" as const,
          disabled: values.busy,
          run: values.importSettings,
        },
        {
          id: "import-plan",
          kind: "custom" as const,
          // No label: the template shows only what an export or import answers.
          label: "",
          // The search cannot read the template: the texts of the import preview.
          keywords: ["Merge", "Replace"],
          get template() {
            return importPlan();
          },
        },
      ],
    },
  ];
  const setup = [
    {
      id: "setup",
      title: "Setup",
      description:
        "Check the tools of this computer, choose the default agent and the appearance, and " +
        "install the agent integration.",
      items: [
        {
          id: "open-setup",
          kind: "action" as const,
          label: "First-run setup",
          buttonLabel: "Open Setup",
          severity: "secondary" as const,
          run: values.openSetup,
        },
      ],
    },
  ];
  return [
    {
      id: "setup",
      group: HX_SETTINGS_GROUP_GENERAL,
      title: "Setup",
      sections: () => setup,
    },
    {
      id: "transfer",
      group: HX_SETTINGS_GROUP_GENERAL,
      title: "Export & import",
      sections: () => sections,
    },
  ];
}

/**
 * The General pages of the settings view: registers them while it exists and holds the template of
 * their custom item. Renders nothing itself.
 */
@Component({
  selector: "app-general-settings",
  imports: [HxMessage, SettingsImportPanel],
  templateUrl: "./general-settings.html",
  styleUrl: "./general-settings.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class GeneralSettings {
  protected readonly transfer = inject(SettingsTransfer);

  /** A static query: helix reads the template in the first change detection. */
  @ViewChild("importPlan", { static: true })
  private importPlanTemplate!: TemplateRef<unknown>;

  constructor() {
    const registry = inject(HxSettingsRegistry);
    const onboarding = inject(Onboarding);
    const pages = generalPages(() => this.importPlanTemplate, {
      busy: () => this.transfer.busy(),
      exportSettings: () => this.transfer.export(),
      importSettings: () => this.transfer.choose("all"),
      openSetup: () => onboarding.open(),
    });
    const undo = pages.map((page) => registry.registerPage(page));
    inject(DestroyRef).onDestroy(() => undo.reverse().forEach((remove) => remove()));
  }
}
