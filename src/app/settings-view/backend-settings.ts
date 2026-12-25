import {
  ChangeDetectionStrategy,
  Component,
  computed,
  DestroyRef,
  effect,
  inject,
  signal,
  type TemplateRef,
  untracked,
  ViewChild,
} from "@angular/core";
import {
  type HxCustomSettingItem,
  type HxSettingsGroup,
  type HxSettingsPage,
  HxSettingsRegistry,
  type HxSettingsSection,
} from "@gravionlabs/helix-app";
import { HxButton, HxField, HxInput, HxMessage, HxTag } from "@gravionlabs/helix-ui";
import { agentSupport, HOOK_AGENT_KINDS } from "../core/backend";
import { agentName, hookKey, HooksOffer, installAction, stateTag } from "../core/hooks-offer";
import { ServerRestart } from "../core/server-restart";
import { type HarnessInfo, parseHarnesses, SettingsStore } from "../core/settings";
import { type AgentAction, parseAgentActions } from "../core/agent-actions-model";
import { paneDir } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { type SystemNotificationSettings } from "../core/system-notification-settings";
import { TauriBridge } from "../core/tauri";
import { UiState } from "../core/ui-state";
import { WorktreeRuleSetting } from "../core/worktree-rule-setting";
import { MachinesPage } from "../machines-page/machines-page";
import { AccountsEditor } from "./accounts-editor";
import { DevicesSettings } from "./devices-settings";
import { type IconUse, labelIconWarnings } from "./label-icon-warnings";
import { NotificationsPage } from "./notifications-page";

export const BACKEND_GROUP: HxSettingsGroup = {
  id: "backend",
  title: "Backend",
  order: 200,
};

/** The templates of the custom items, by item. */
export interface BackendTemplates {
  readonly writeError: TemplateRef<unknown>;
  readonly historyLimit: TemplateRef<unknown>;
  readonly worktreeLimit: TemplateRef<unknown>;
  readonly needsYouLabels: TemplateRef<unknown>;
  readonly cloudPoll: TemplateRef<unknown>;
  readonly hooks: TemplateRef<unknown>;
  readonly harnesses: TemplateRef<unknown>;
  readonly models: TemplateRef<unknown>;
  readonly agentActions: TemplateRef<unknown>;
  readonly githubHosts: TemplateRef<unknown>;
  readonly labelIcons: TemplateRef<unknown>;
  readonly agentKinds: TemplateRef<unknown>;
  readonly notifications: TemplateRef<unknown>;
  readonly machines: TemplateRef<unknown>;
  readonly devices: TemplateRef<unknown>;
  readonly accounts: TemplateRef<unknown>;
}

interface Toggle {
  readonly get: () => boolean;
  readonly set: (value: boolean) => Promise<void>;
}

/** What the declarative items read and write; `set` saves at once. */
export interface BackendValues {
  readonly writeError: () => string | null;
  readonly serverVersion: () => string;
  readonly serverState: () => string;
  readonly socketPath: () => string;
  readonly logPath: () => string;
  readonly restartServer: () => void;
  readonly keepHistory: Toggle;
  readonly lowPriority: Toggle;
  readonly classicRenderer: Toggle;
  readonly keepAwake: Toggle;
  readonly githubIssueMirror: Toggle;
  readonly worktreeStarts: Toggle;
  readonly crossSpaceStarts: Toggle;
  readonly removeWorktrees: Toggle;
  readonly deliver: Toggle;
  readonly systemNotifications: Toggle;
  readonly notificationBlocked: Toggle;
  readonly notificationError: Toggle;
  readonly notificationDone: Toggle;
  readonly notificationQuestion: Toggle;
}

/** The ids of the two limits of the terminal history, with the setting each one writes. */
export const HISTORY_LIMITS = {
  "history-per-terminal": "perTerminalMib",
  "history-total": "totalMib",
} as const;

export type HistoryLimit = keyof typeof HISTORY_LIMITS;

const HISTORY_NOTE =
  "Privacy: with this on, everything a terminal prints (including anything secret that appears " +
  "on screen) is stored in files in the server's state directory, readable only by you, so a " +
  "terminal can show its output again after a reboot. Turning it off stops writing; the logs " +
  "that exist stay until their terminal is closed. Closing a terminal removes its log.";

/**
 * A custom item; `keywords` are the texts inside the template: the search cannot read them. `template`
 * is read when the item is shown.
 */
function custom(
  id: string,
  keywords: readonly string[],
  template: () => TemplateRef<unknown>,
): HxCustomSettingItem {
  return {
    id,
    kind: "custom",
    label: "",
    keywords,
    get template() {
      return template();
    },
  };
}

/** The pages of the Backend group, in their order. */
export function backendPages(
  templates: () => BackendTemplates,
  values: BackendValues,
): HxSettingsPage[] {
  const block = (
    id: string,
    title: string | undefined,
    template: keyof BackendTemplates,
    keywords: readonly string[],
  ): HxSettingsSection => ({
    id,
    title,
    items: [custom(id, keywords, () => templates()[template])],
  });
  const readonly = (id: string, label: string, value: () => string) => ({
    id,
    kind: "readonly" as const,
    label,
    value,
  });
  // A number item of helix saves on every key and raises a value below `min` to it: while a new limit
  // is typed, the server would drop history down to the first digit. These fields save on change.
  const limit = (id: HistoryLimit, label: string) =>
    custom(id, [label], () => templates().historyLimit);

  const server: HxSettingsSection[] = [
    {
      id: "server",
      title: "Server",
      items: [
        readonly("server-version", "Version", values.serverVersion),
        readonly("server-state", "State", values.serverState),
        readonly("server-socket", "Socket", values.socketPath),
        readonly("server-log", "Log", values.logPath),
        {
          id: "restart-server",
          kind: "action",
          label: "poimen-server",
          buttonLabel: "Restart server…",
          severity: "secondary",
          keywords: ["Restart server"],
          run: values.restartServer,
        },
      ],
    },
    {
      id: "terminals",
      title: "Terminals",
      items: [
        {
          id: "low-priority",
          kind: "toggle",
          label: "Run terminals at a low CPU share",
          description:
            "Applies to new terminals. It only acts when the machine is busy: then agents and " +
            "builds in terminals give way to the rest of the desktop.",
          keywords: ["CPU", "priority", "load"],
          ...values.lowPriority,
        },
      ],
    },
    {
      id: "history",
      title: "Terminal history",
      items: [
        {
          id: "keep-history",
          kind: "toggle",
          label: "Keep terminal history on disk",
          description: HISTORY_NOTE,
          ...values.keepHistory,
        },
        limit("history-per-terminal", "Limit per terminal (MiB)"),
        limit("history-total", "Limit in total (MiB)"),
      ],
    },
    block("hooks", "Agent hooks and MCP", "hooks", ["Install hooks", "Refresh"]),
  ];
  const agents: HxSettingsSection[] = [
    block("harnesses", "Harnesses", "harnesses", [
      "Command",
      "Availability",
      "Exit input",
      "Resume arguments",
    ]),
    block("models", "Models", "models", ["Harness"]),
    {
      id: "options",
      items: [
        {
          id: "classic-renderer",
          kind: "toggle",
          label: "Claude Code: classic renderer (scrollbar in poimen; no focus view)",
          description:
            "Sets CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN=1 in terminals created afterwards; " +
            "running terminals keep their environment. Inside Claude Code, /tui default is the " +
            "alternative.",
          ...values.classicRenderer,
        },
        {
          id: "keep-awake",
          kind: "toggle",
          label: "Keep the machine awake while agents work",
          description:
            "The server holds a sleep inhibitor while an agent is working or a run is running, " +
            "and lets go a minute after the last one stopped. It works with the app closed. " +
            "While the app runs, work on a connected machine keeps this machine awake too; " +
            "the display may still sleep.",
          ...values.keepAwake,
        },
        {
          id: "worktree-starts",
          kind: "toggle",
          label: "Start agents on new worktrees without asking",
          description:
            "An agent starts agents on new worktrees of any repository open here, and prompts and " +
            "stops them, with no question; each start shows in the notification center. Off, " +
            "every such start asks, unless a grant covers it. Until you choose, the first one " +
            "asks. For agents on this computer.",
          ...values.worktreeStarts,
        },
        {
          id: "cross-space-starts",
          kind: "toggle",
          label: "Let agents start terminals and agents in other spaces without asking",
          description:
            "An agent opens terminals and starts agents in any other space, and makes new spaces, " +
            "with no question, and prompts and stops what it started; each start shows in the " +
            "notification center. It cannot write into or stop a session it did not start. Off, " +
            "every such start asks, unless a grant covers it. For agents on this computer.",
          ...values.crossSpaceStarts,
        },
        custom(
          "worktree-limit",
          ["Agents started without asking"],
          () => templates().worktreeLimit,
        ),
        custom("needs-you-labels", ["Needs-you labels"], () => templates().needsYouLabels),
        custom("cloud-poll", ["Cloud run interval"], () => templates().cloudPoll),
        {
          id: "remove-worktrees",
          kind: "toggle",
          label: "Remove the worktree of a finished worker",
          description:
            "When the agents in a worktree that start_agent created are done, and it is detached or " +
            "its branch is merged or deleted on the remote, the server closes its terminals and " +
            "removes it with the local branch. Uncommitted or unpushed work stays.",
          ...values.removeWorktrees,
        },
        {
          id: "deliver",
          kind: "toggle",
          label: "GravionLabs Deliver",
          description:
            "Offers Deliver milestone… and Deliver…, which start one of the runners of your " +
            "config.json or an agent with your prompt. Off hides both. The Runs view stays.",
          ...values.deliver,
        },
      ],
    },
    block("agent-actions", "Agent actions", "agentActions", ["Prompt", "Source"]),
    {
      id: "github-mirror",
      items: [
        {
          id: "issue-mirror",
          kind: "toggle",
          label: "Read issues from the local pinax mirror",
          description:
            "Off reads the issues from GitHub on every load and hides their age. The mirror " +
            "stays on disk.",
          ...values.githubIssueMirror,
        },
      ],
    },
    block("github-hosts", "GitHub Enterprise Server", "githubHosts", ["GitHub hosts"]),
    block("label-icons", "Label icons", "labelIcons", ["Label icons"]),
    block("agent-kinds", "Supported agents", "agentKinds", ["Support"]),
  ];
  const notificationsOff = () => !values.systemNotifications.get();
  const kind = (id: string, label: string, toggle: Toggle) => ({
    id,
    kind: "toggle" as const,
    label,
    disabled: notificationsOff,
    ...toggle,
  });
  const notifications: HxSettingsSection[] = [
    {
      id: "system-notifications",
      title: "System notifications",
      items: [
        {
          id: "system-notifications",
          kind: "toggle",
          label: "Show system notifications",
          description:
            "A notification of your system while the poimen window is not focused. With poimen " +
            "closed nothing is shown; the command or URL below works then.",
          ...values.systemNotifications,
        },
        kind("system-notification-blocked", "When an agent is blocked", values.notificationBlocked),
        kind("system-notification-error", "When an agent failed", values.notificationError),
        kind("system-notification-done", "When an agent is done", values.notificationDone),
        {
          ...kind(
            "system-notification-question",
            "Show the question of the agent",
            values.notificationQuestion,
          ),
          description: "The text can show on a locked or shared screen.",
        },
      ],
    },
    block("notifications", "Command or URL", "notifications", [
      "Blocked",
      "Done",
      "Test",
      "Command",
      "System notification",
      "Send test",
    ]),
  ];
  const machines = [
    block("machines", undefined, "machines", ["Remote machines", "Check machine", "Add machine"]),
  ];
  const phones = [
    block("devices", undefined, "devices", [
      "Relay URL",
      "Pair a phone",
      "Paired phones",
      "Revoke",
      "May approve permission requests",
    ]),
  ];
  const accounts = [
    block("accounts", undefined, "accounts", [
      "Add account",
      "Accounts",
      "Log in",
      "CLAUDE_CONFIG_DIR",
    ]),
  ];

  const errorSection: HxSettingsSection = {
    id: "write-error",
    items: [custom("write-error", [], () => templates().writeError)],
  };
  const pages: [string, string, boolean, readonly HxSettingsSection[]][] = [
    ["server", "Server", false, server],
    ["notifications", "Notifications", false, notifications],
    ["machines", "Machines", true, machines],
    ["phones", "Phones", false, phones],
    ["agents", "Agents", false, agents],
    ["accounts", "Accounts", false, accounts],
  ];
  return pages.map(([id, title, wide, sections], order) => ({
    id,
    group: BACKEND_GROUP.id,
    title,
    order,
    wide,
    sections: () => (values.writeError() ? [errorSection, ...sections] : sections),
  }));
}

/**
 * The Backend group of the settings view: registers its pages while it exists and holds the templates
 * of their custom items. Renders nothing itself.
 */
@Component({
  selector: "app-backend-settings",
  imports: [
    AccountsEditor,
    DevicesSettings,
    HxButton,
    HxField,
    HxInput,
    HxMessage,
    HxTag,
    MachinesPage,
    NotificationsPage,
  ],
  templateUrl: "./backend-settings.html",
  styleUrl: "./backend-settings.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class BackendSettings {
  private readonly store = inject(SettingsStore);
  private readonly bridge = inject(TauriBridge);
  protected readonly hooks = inject(HooksOffer);
  protected readonly stateTag = stateTag;
  protected readonly installAction = installAction;
  protected readonly hookKey = hookKey;
  /** The hooks table: each agent's default directory, then each account directory (#1602). */
  protected readonly hookRows = computed(() => [
    ...this.hooks.statuses(),
    ...this.hooks.accounts(),
  ]);
  protected readonly agentName = agentName;
  protected readonly agentSupport = agentSupport;
  protected readonly agentKinds = HOOK_AGENT_KINDS;

  /** Static queries: helix reads the templates in the first change detection. */
  @ViewChild("writeErrorMessage", { static: true })
  private writeErrorTemplate!: TemplateRef<unknown>;
  @ViewChild("historyLimit", { static: true })
  private historyLimitTemplate!: TemplateRef<unknown>;
  @ViewChild("worktreeLimitField", { static: true })
  private worktreeLimitTemplate!: TemplateRef<unknown>;
  @ViewChild("cloudPollField", { static: true })
  private cloudPollTemplate!: TemplateRef<unknown>;
  @ViewChild("needsYouLabelsField", { static: true })
  private needsYouLabelsTemplate!: TemplateRef<unknown>;
  @ViewChild("githubHostsField", { static: true })
  private githubHostsTemplate!: TemplateRef<unknown>;
  @ViewChild("labelIconsNote", { static: true })
  private labelIconsTemplate!: TemplateRef<unknown>;
  @ViewChild("hookTable", { static: true })
  private hooksTemplate!: TemplateRef<unknown>;
  @ViewChild("harnessTable", { static: true })
  private harnessesTemplate!: TemplateRef<unknown>;
  @ViewChild("modelTable", { static: true })
  private modelsTemplate!: TemplateRef<unknown>;
  @ViewChild("actionTable", { static: true })
  private agentActionsTemplate!: TemplateRef<unknown>;
  @ViewChild("kindTable", { static: true })
  private agentKindsTemplate!: TemplateRef<unknown>;
  @ViewChild("notificationsPage", { static: true })
  private notificationsTemplate!: TemplateRef<unknown>;
  @ViewChild("machinesPage", { static: true })
  private machinesTemplate!: TemplateRef<unknown>;
  @ViewChild("devicesPage", { static: true })
  private devicesTemplate!: TemplateRef<unknown>;
  @ViewChild("accountsPage", { static: true })
  private accountsTemplate!: TemplateRef<unknown>;

  protected readonly worktreeRule = inject(WorktreeRuleSetting);
  protected readonly writeError = this.store.writeError;
  protected readonly settings = this.store.settings;
  protected readonly harnesses = signal<HarnessInfo[]>([]);
  protected readonly agentActions = signal<AgentAction[]>([]);
  private readonly iconUses = signal<IconUse[]>([]);
  protected readonly labelIconWarnings = computed(() =>
    labelIconWarnings(this.settings().warnings, this.iconUses()),
  );
  private readonly socketPath = signal("");
  private readonly logPath = signal("");

  private systemNotification(key: keyof SystemNotificationSettings): Toggle {
    return {
      get: () => this.settings().systemNotifications[key],
      set: (on) => this.store.setSystemNotification(key, on),
    };
  }

  constructor() {
    const registry = inject(HxSettingsRegistry);
    const ui = inject(UiState);
    const restart = inject(ServerRestart);
    const spaces = inject(SpacesStore);
    const pages = backendPages(() => this.templates(), {
      writeError: () => this.writeError(),
      serverVersion: () => spaces.info()?.version ?? "unknown",
      serverState: () => spaces.backend()?.state ?? "unknown",
      socketPath: () => this.socketPath() || "unknown",
      logPath: () => this.logPath() || "unknown",
      restartServer: () => restart.askRestart(),
      keepHistory: {
        get: () => this.settings().terminalHistory.enabled,
        set: async (enabled) =>
          void (await this.store.setTerminalHistory({
            ...this.settings().terminalHistory,
            enabled,
          })),
      },
      lowPriority: {
        get: () => this.settings().lowTerminalPriority,
        set: (on) => this.store.setLowTerminalPriority(on),
      },
      classicRenderer: {
        get: () => this.settings().claudeClassicRenderer,
        set: (on) => this.store.setClaudeClassicRenderer(on),
      },
      keepAwake: {
        get: () => this.settings().keepAwake,
        set: (on) => this.store.setKeepAwake(on),
      },
      githubIssueMirror: {
        get: () => this.settings().githubIssueMirror,
        set: (on) => this.store.setGithubIssueMirror(on),
      },
      worktreeStarts: {
        get: () => this.worktreeRule.rule().mode === "allow",
        set: async (on) => void (await this.worktreeRule.setAllowed(on)),
      },
      crossSpaceStarts: {
        get: () => this.worktreeRule.rule().crossSpace,
        set: async (on) => void (await this.worktreeRule.setCrossSpace(on)),
      },
      removeWorktrees: {
        get: () => this.settings().removeFinishedWorktrees,
        set: (on) => this.store.setRemoveFinishedWorktrees(on),
      },
      deliver: {
        get: () => this.store.deliverEnabled(),
        set: (on) => this.store.setDeliverEnabled(on),
      },
      systemNotifications: this.systemNotification("enabled"),
      notificationBlocked: this.systemNotification("blocked"),
      notificationError: this.systemNotification("error"),
      notificationDone: this.systemNotification("done"),
      notificationQuestion: this.systemNotification("showQuestion"),
    });
    const undo = [
      registry.registerGroup(BACKEND_GROUP),
      ...pages.map((page) => registry.registerPage(page)),
    ];
    inject(DestroyRef).onDestroy(() => undo.reverse().forEach((remove) => remove()));
    // The page was named after herdr, the former backend (#174).
    registry.retire("herdr", "server");

    /** The id of the page shown. */
    const currentId = computed(() => registry.resolve(ui.settingsPage() ?? "")?.id);
    effect(() => {
      const id = currentId();
      if (id === "server") untracked(() => this.readServer());
      // The hook state of each account directory comes with the same read.
      if (id === "accounts") untracked(() => void this.hooks.refresh());
    });
    // The icon names of config.json and of the project files of the open repositories.
    effect(() => {
      const roots = this.settings().explorerRoots;
      if (currentId() !== "agents") return;
      untracked(() => {
        const open = spaces.snapshot().terminals.flatMap((t) => paneDir(t) ?? []);
        void this.bridge
          .invoke<IconUse[]>("github_configured_icons", { dirs: [...new Set([...roots, ...open])] })
          .then((used) => this.iconUses.set(used ?? []))
          .catch(() => this.iconUses.set([]));
      });
    });
    // The harnesses come from config.json, so they are read again when the settings change.
    effect(() => {
      this.settings();
      untracked(() => void this.worktreeRule.load());
      void this.bridge
        .invoke<unknown>("get_harnesses")
        .then((raw) => this.harnesses.set(parseHarnesses(raw)))
        .catch(() => this.harnesses.set([]));
      void this.bridge
        .invoke<unknown>("get_agent_actions", { root: null })
        .then((raw) => this.agentActions.set(parseAgentActions(raw)))
        .catch(() => this.agentActions.set([]));
    });
  }

  private readServer(): void {
    void this.hooks.refresh();
    this.bridge
      .invoke<string>("server_socket_path")
      .then((path) => this.socketPath.set(path ?? ""))
      .catch(() => this.socketPath.set(""));
    this.bridge
      .invoke<string>("server_log_path")
      .then((path) => this.logPath.set(path ?? ""))
      .catch(() => this.logPath.set(""));
  }

  private templates(): BackendTemplates {
    return {
      writeError: this.writeErrorTemplate,
      historyLimit: this.historyLimitTemplate,
      worktreeLimit: this.worktreeLimitTemplate,
      needsYouLabels: this.needsYouLabelsTemplate,
      cloudPoll: this.cloudPollTemplate,
      hooks: this.hooksTemplate,
      harnesses: this.harnessesTemplate,
      models: this.modelsTemplate,
      githubHosts: this.githubHostsTemplate,
      labelIcons: this.labelIconsTemplate,
      agentActions: this.agentActionsTemplate,
      agentKinds: this.agentKindsTemplate,
      notifications: this.notificationsTemplate,
      machines: this.machinesTemplate,
      devices: this.devicesTemplate,
      accounts: this.accountsTemplate,
    };
  }

  protected readonly githubHostsText = computed(() => this.settings().githubHosts.join(", "));

  /** Writes the comma-separated hosts; an empty field clears the list. */
  protected setGithubHosts(event: Event): void {
    const input = event.target as HTMLInputElement;
    const hosts = input.value
      .split(/[\s,]+/)
      .map((h) => h.trim())
      .filter((h) => h !== "");
    void this.store.setGithubHosts(hosts);
  }

  /** Writes the limit; a refused value is replaced by the stored one. */
  protected setWorktreeLimit(event: Event): void {
    const input = event.target as HTMLInputElement;
    void this.worktreeRule.setLimit(Number(input.value)).then((ok) => {
      if (!ok) input.value = String(this.worktreeRule.rule().limit);
    });
  }

  /** Writes the interval; anything below the minimum is raised to it. */
  protected setCloudPollSeconds(event: Event): void {
    const input = event.target as HTMLInputElement;
    void this.store
      .setCloudPollSeconds(Number(input.value))
      .then(() => (input.value = String(this.settings().cloudPollSeconds)));
  }

  protected needsYouLabelsText(): string {
    return this.settings().needsYouLabels.join(", ");
  }

  /** Writes the labels of a comma-separated list. */
  protected setNeedsYouLabels(event: Event): void {
    const input = event.target as HTMLInputElement;
    void this.store.setNeedsYouLabels(input.value.split(","));
  }

  protected limitValue(id: HistoryLimit): number {
    return this.settings().terminalHistory[HISTORY_LIMITS[id]];
  }

  /** Writes a limit; a refused value is replaced by the stored one. */
  protected setLimit(id: HistoryLimit, event: Event): void {
    const input = event.target as HTMLInputElement;
    const current = this.settings().terminalHistory;
    const field = HISTORY_LIMITS[id];
    void this.store.setTerminalHistory({ ...current, [field]: Number(input.value) }).then((ok) => {
      if (!ok) input.value = String(current[field]);
    });
  }
}
