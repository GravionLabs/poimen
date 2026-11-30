import { ChangeDetectionStrategy, Component, computed, inject, signal } from "@angular/core";
import { HxButton, HxMessage, HxSelectButton } from "@gravionlabs/helix-ui";
import { agentName } from "../core/backend";
import { SettingsStore } from "../core/settings";
import { parseSpaceLayout, sameLayout } from "../core/space-layout";
import { isDefaultTemplate } from "../core/space-templates";
import { TauriBridge } from "../core/tauri";
import {
  ownRootCommand,
  parseSetupAgents,
  reseeds,
  withDefaultAgent,
  type SetupAgents,
} from "./agent-choice";

/** Setup step `agent`: the default agent of new spaces. Writes only on a choice. */
@Component({
  selector: "app-agent-step",
  imports: [HxButton, HxMessage, HxSelectButton],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./agent-step.html",
  styleUrl: "./step.css",
})
export class AgentStep {
  private readonly bridge = inject(TauriBridge);
  private readonly store = inject(SettingsStore);

  protected readonly setup = signal<SetupAgents | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly busy = signal(false);

  protected readonly options = computed(() =>
    (this.setup()?.agents ?? []).map((id) => ({ value: id, label: agentName(id) })),
  );
  protected readonly current = computed(
    () => this.store.settings().spaceTemplates.find(isDefaultTemplate)?.agent ?? null,
  );
  protected readonly rootCommand = computed(() => {
    const setup = this.setup();
    return setup ? ownRootCommand(this.store.settings(), setup) : null;
  });

  constructor() {
    void this.load();
  }

  protected async load(): Promise<SetupAgents | null> {
    let setup: SetupAgents | null = null;
    try {
      setup = parseSetupAgents(await this.bridge.invoke<unknown>("setup_agents"));
      this.error.set(setup ? null : "The agents could not be read.");
    } catch (e) {
      this.error.set(`The agents could not be read: ${String(e)}`);
    }
    this.setup.set(setup);
    return setup;
  }

  /**
   * Writes the default template's agent and, while `spaces.layout` is the seeded one, that layout
   * with the agent in the root pane. A failed write is reported by the settings store.
   */
  protected async choose(agent: unknown): Promise<void> {
    if (typeof agent !== "string" || this.busy()) return;
    this.busy.set(true);
    try {
      // The config may have changed since the step opened.
      const setup = await this.load();
      if (!setup) return;
      const settings = this.store.settings();
      // Writing the list would drop the entries the backend could not read.
      if (settings.warnings.some((w) => w.startsWith("spaceTemplates"))) {
        this.error.set("spaceTemplates in config.json has errors. Fix them, then choose again.");
        return;
      }
      const reseed = reseeds(settings, setup);
      const templates = withDefaultAgent(settings.spaceTemplates, agent);
      if (templates && !(await this.store.setSpaceTemplates(templates))) return;
      const config = setup.layouts[agent];
      const layout = reseed ? parseSpaceLayout(config) : null;
      const written = this.store.settings().spacesLayout;
      if (layout && !(written && sameLayout(written.panes, layout.panes))) {
        await this.store.setSpacesLayout(layout, config);
      }
    } finally {
      this.busy.set(false);
    }
  }
}
