import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  inject,
  Injector,
  type TemplateRef,
  ViewChild,
} from "@angular/core";
import {
  HX_SETTINGS_GROUP_GENERAL,
  HxReleaseNotesService,
  HxSettingsRegistry,
  type HxSettingsPage,
} from "@gravionlabs/helix-app";
import { HxButton, HxMessage, HxTag } from "@gravionlabs/helix-ui";
import { SettingsTransfer } from "../core/settings-transfer";
import { actionLabel, SkillStubs } from "../core/skill-stubs";
import { Onboarding } from "../onboarding/onboarding";
import { LoadingRows } from "../ui/loading/loading-rows";
import { SettingsImportPanel } from "./settings-import-panel";

/** What the items of the General pages read and call. */
export interface GeneralValues {
  readonly busy: () => boolean;
  readonly exportSettings: () => Promise<void>;
  readonly importSettings: () => Promise<void>;
  readonly openSetup: () => void;
  readonly showReleaseNotes: () => Promise<void>;
  /** The skill stubs (#1345): busy or nothing to write, and the install. */
  readonly skillsDisabled: () => boolean;
  readonly installSkills: () => Promise<void>;
}

/**
 * The poimen pages of helix's General group. `importPlan` renders the outcome of an export or import
 * and the confirmation of a pending import; `skillFiles` the files the skill install would write.
 */
export function generalPages(
  importPlan: () => TemplateRef<unknown>,
  values: GeneralValues,
  skillFiles: () => TemplateRef<unknown>,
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
    {
      id: "skills",
      title: "Agent skills",
      description:
        "A short skill per poimen guide in the skill directory of each agent that is set up " +
        "(~/.claude/skills, ~/.copilot/skills, ~/.config/opencode/skills). The skill tells the " +
        "agent to read the guide from the poimen binary. A file you changed is kept.",
      items: [
        {
          id: "install-skills",
          kind: "action" as const,
          label: "Install or update skills",
          buttonLabel: "Install skills",
          severity: "secondary" as const,
          disabled: values.skillsDisabled,
          run: values.installSkills,
        },
        {
          id: "skill-files",
          kind: "custom" as const,
          // No label: the template lists the files per agent.
          label: "",
          keywords: ["skills", "SKILL.md", "poimen skills install"],
          get template() {
            return skillFiles();
          },
        },
      ],
    },
  ];
  const releaseNotes = [
    {
      id: "release-notes",
      title: "Release notes",
      description: "What changed in the recent releases of poimen.",
      items: [
        {
          id: "show-release-notes",
          kind: "action" as const,
          label: "Release notes",
          buttonLabel: "Show release notes",
          severity: "secondary" as const,
          run: values.showReleaseNotes,
        },
      ],
    },
  ];
  return [
    {
      id: "release-notes",
      group: HX_SETTINGS_GROUP_GENERAL,
      title: "Release notes",
      sections: () => releaseNotes,
    },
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
  imports: [HxButton, HxMessage, HxTag, LoadingRows, SettingsImportPanel],
  templateUrl: "./general-settings.html",
  styleUrl: "./general-settings.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class GeneralSettings {
  protected readonly transfer = inject(SettingsTransfer);
  protected readonly skills = inject(SkillStubs);
  protected readonly actionLabel = actionLabel;

  /** A static query: helix reads the template in the first change detection. */
  @ViewChild("importPlan", { static: true })
  private importPlanTemplate!: TemplateRef<unknown>;

  @ViewChild("skillFiles", { static: true })
  private skillFilesTemplate!: TemplateRef<unknown>;

  constructor() {
    const registry = inject(HxSettingsRegistry);
    const onboarding = inject(Onboarding);
    // Read on the click only: the service needs the app's message service.
    const injector = inject(Injector);
    const pages = generalPages(
      () => this.importPlanTemplate,
      {
        busy: () => this.transfer.busy(),
        exportSettings: () => this.transfer.export(),
        importSettings: () => this.transfer.choose("all"),
        openSetup: () => onboarding.open(),
        showReleaseNotes: () => injector.get(HxReleaseNotesService).show(),
        skillsDisabled: () => this.skills.busy() || this.skills.upToDate(),
        installSkills: () => this.skills.install(),
      },
      () => this.skillFilesTemplate,
    );
    void this.skills.load();
    const undo = pages.map((page) => registry.registerPage(page));
    inject(DestroyRef).onDestroy(() => undo.reverse().forEach((remove) => remove()));
  }
}
