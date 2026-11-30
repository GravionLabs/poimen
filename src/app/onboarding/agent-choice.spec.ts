import { describe, expect, it } from "vitest";
import { DEFAULT_SETTINGS } from "../core/settings";
import type { SpaceTemplate } from "../core/space-templates";
import { ownRootCommand, parseSetupAgents, reseeds, withDefaultAgent } from "./agent-choice";

const template = (patch: Partial<SpaceTemplate> = {}): SpaceTemplate => ({
  name: "default",
  dir: null,
  remote: null,
  agent: "claude",
  model: null,
  layout: null,
  ...patch,
});
const panes = (command: string | null) => ({
  panes: [{ name: "agent", command, split: null }],
});
const seeded = { agents: ["claude"], seeded: true, layouts: {} };
const edited = { ...seeded, seeded: false };
const settings = (patch: Partial<typeof DEFAULT_SETTINGS> = {}) => ({
  ...DEFAULT_SETTINGS,
  spaceTemplates: [template()],
  spacesLayout: panes("claude"),
  ...patch,
});
const named = (name: string, command: string | null) => ({
  name,
  tabs: [
    {
      name: "t",
      root: { kind: "terminal" as const, name: null, command, cwd: null },
      children: [],
      place: null,
    },
  ],
});

describe("withDefaultAgent", () => {
  it("changes only the default template and drops its model", () => {
    const other = template({ name: "work", dir: "~/work", model: "opus" });
    const next = withDefaultAgent([other, template({ model: "opus" })], "copilot");
    expect(next).toEqual([other, template({ agent: "copilot" })]);
    expect(next![0]).toBe(other);
  });

  it("changes nothing for the agent it has", () => {
    expect(withDefaultAgent([template({ model: "opus" })], "claude")).toBeNull();
  });

  it("adds a default template with a free name", () => {
    const taken = [
      template({ name: "default", dir: "~/a" }),
      template({ name: "default-2", dir: "~/b" }),
    ];
    expect(withDefaultAgent(taken, "copilot")!.at(-1)).toEqual(
      template({ name: "default-3", agent: "copilot" }),
    );
  });
});

describe("reseeds and ownRootCommand", () => {
  it("rewrites a seeded spaces.layout the default template uses", () => {
    expect(reseeds(settings(), seeded)).toBe(true);
    expect(ownRootCommand(settings(), seeded)).toBeNull();
    expect(reseeds(settings({ spaceTemplates: [] }), seeded)).toBe(true);
    expect(reseeds(settings({ spaceTemplates: [template({ layout: "default" })] }), seeded)).toBe(
      true,
    );
  });

  it("keeps an edited spaces.layout and names its root command", () => {
    const own = settings({ spacesLayout: panes("htop") });
    expect(reseeds(own, edited)).toBe(false);
    expect(ownRootCommand(own, edited)).toBe("htop");
    expect(ownRootCommand(settings({ spacesLayout: panes(null) }), edited)).toBeNull();
  });

  it("keeps a layout of the default template", () => {
    const inline = settings({ spaceTemplates: [template({ layout: panes("vim") })] });
    expect(reseeds(inline, seeded)).toBe(false);
    expect(ownRootCommand(inline, seeded)).toBe("vim");
    const ref = settings({
      spaceTemplates: [template({ layout: "review" })],
      layouts: [named("review", "lazygit")],
    });
    expect(reseeds(ref, seeded)).toBe(false);
    expect(ownRootCommand(ref, seeded)).toBe("lazygit");
  });

  it("keeps layouts[] default, which wins over spaces.layout", () => {
    const own = settings({ layouts: [named("default", "make")] });
    expect(reseeds(own, seeded)).toBe(false);
    expect(ownRootCommand(own, seeded)).toBe("make");
  });

  it("reads the first terminal of a split root", () => {
    const layout = named("default", null);
    const leaf = (command: string) => ({
      kind: "terminal" as const,
      name: null,
      command,
      cwd: null,
    });
    const split = {
      ...layout,
      tabs: [
        {
          ...layout.tabs[0],
          root: {
            kind: "split" as const,
            direction: "right" as const,
            ratio: 0.5,
            children: [leaf("one"), leaf("two")] as [
              ReturnType<typeof leaf>,
              ReturnType<typeof leaf>,
            ],
          },
        },
      ],
    };
    expect(ownRootCommand(settings({ layouts: [split] }), seeded)).toBe("one");
  });
});

describe("parseSetupAgents", () => {
  it("reads the answer and refuses a malformed one", () => {
    const raw = { agents: ["claude", 1], seeded: true, layouts: { claude: { panes: [] }, x: 2 } };
    expect(parseSetupAgents(raw)).toEqual({
      agents: ["claude"],
      seeded: true,
      layouts: { claude: { panes: [] } },
    });
    expect(parseSetupAgents(null)).toBeNull();
    expect(parseSetupAgents({ agents: "claude" })).toBeNull();
  });
});
