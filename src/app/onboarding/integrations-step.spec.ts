// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { HooksOffer, type HookStatus } from "../core/hooks-offer";
import { HooksInfo } from "../hooks-dialog/hooks-info";
import { IntegrationsStep } from "./integrations-step";
import { buttonNamed, useTemplate } from "./testing.mock";

function setup(statuses: HookStatus[], errors: Record<string, string> = {}) {
  const offer = {
    statuses: signal(statuses),
    cli: signal(new Set(["claude", "copilot"])),
    busy: signal(false),
    installing: signal<string | null>(null),
    errors: signal(errors),
    refresh: vi.fn(),
    installAgent: vi.fn(),
    dismiss: vi.fn(),
  };
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({ providers: [{ provide: HooksOffer, useValue: offer }] });
  useTemplate(IntegrationsStep, "integrations-step");
  useTemplate(HooksInfo, "hooks-info", "hooks-dialog");
  const fixture = TestBed.createComponent(IntegrationsStep);
  const declined = vi.fn();
  fixture.componentInstance.declined.subscribe(declined);
  fixture.detectChanges();
  return { offer, declined, root: fixture.nativeElement as HTMLElement };
}

describe("IntegrationsStep (#1443)", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  it("reads the states and installs nothing on open", () => {
    const { offer, root } = setup([{ agent: "claude", state: "missing", mcp: "missing" }]);
    expect(offer.refresh).toHaveBeenCalledOnce();
    expect(offer.installAgent).not.toHaveBeenCalled();
    expect(offer.dismiss).not.toHaveBeenCalled();
    expect(root.querySelector(".mcp")!.textContent).toContain("poimen mcp");
  });

  it("offers one action per installed agent that lacks something", () => {
    const { offer, root } = setup([
      { agent: "claude", state: "missing", mcp: "missing" },
      { agent: "copilot", state: "installed", mcp: "installed" },
      { agent: "gemini", state: "missing" },
    ]);
    expect(root.querySelectorAll("[data-agent]")).toHaveLength(2);
    expect(root.querySelectorAll(".install")).toHaveLength(1);
    buttonNamed(root, "Install hooks and MCP").click();
    expect(offer.installAgent).toHaveBeenCalledWith("claude");
  });

  it('declines the offer only with "Not now"', () => {
    const { offer, declined, root } = setup([{ agent: "claude", state: "missing" }]);
    buttonNamed(root, "Not now").click();
    expect(offer.dismiss).toHaveBeenCalledOnce();
    expect(declined).toHaveBeenCalledOnce();
  });

  it('has no "Not now" when everything is installed', () => {
    const { root } = setup([{ agent: "claude", state: "installed", mcp: "installed" }]);
    expect(root.querySelector(".not-now")).toBeNull();
  });

  it("shows an install error at its agent", () => {
    const { root } = setup([{ agent: "claude", state: "missing" }], { claude: "boom" });
    expect(root.querySelector('[data-agent="claude"] .error')!.textContent).toContain("boom");
  });

  it("says when no agent can be set up", () => {
    expect(setup([]).root.querySelector(".none")).not.toBeNull();
  });
});
