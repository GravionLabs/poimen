// @vitest-environment jsdom
import { Component, signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import type { SetupStep } from "../core/onboarding-state";
import { expectFocusInside, focusOpener, press } from "../ui/dialog-shell/dialog-contract";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { HxButton } from "@gravionlabs/helix-ui";
import { Onboarding } from "./onboarding";
import { OnboardingDialog } from "./onboarding-dialog";
import { buttonNamed, useTemplate } from "./testing.mock";

/** The steps have their own specs. */
@Component({ selector: "app-tools-step", template: "tools step" })
class ToolsStub {}

async function setup(start: SetupStep | null = "tools") {
  const step = signal<SetupStep | null>(start);
  const onboarding = {
    step,
    startIfDue: vi.fn(),
    go: vi.fn((s: SetupStep) => step.set(s)),
    move: vi.fn(),
    dismiss: vi.fn(() => step.set(null)),
    finish: vi.fn(),
  };
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({ providers: [{ provide: Onboarding, useValue: onboarding }] });
  useTemplate(OnboardingDialog, "onboarding-dialog");
  TestBed.overrideComponent(OnboardingDialog, {
    set: { imports: [HxButton, DialogShell, ToolsStub], schemas: [] },
  });
  const fixture = TestBed.createComponent(OnboardingDialog);
  const settle = async () => {
    fixture.detectChanges();
    await fixture.whenStable();
  };
  await settle();
  return { onboarding, step, fixture, settle, root: fixture.nativeElement as HTMLElement };
}

describe("OnboardingDialog (#1443)", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  it("asks the service whether to open, and renders nothing while closed", async () => {
    const { onboarding, root } = await setup(null);
    expect(onboarding.startIfDue).toHaveBeenCalled();
    expect(root.querySelector("dialog")).toBeNull();
  });

  it("shows the six steps with the current one marked, and each can be clicked", async () => {
    const { onboarding, root, settle } = await setup();
    const items = [...root.querySelectorAll<HTMLButtonElement>(".steps button")];
    expect(items.map((b) => b.textContent!.trim())).toEqual([
      "1. Tools",
      "2. Agent",
      "3. Appearance",
      "4. Integrations",
      "5. Notifications",
      "6. Space",
    ]);
    expect(items[0].getAttribute("aria-current")).toBe("step");
    items[5].click();
    await settle();
    expect(onboarding.go).toHaveBeenCalledWith("space");
    expect(root.querySelector('[data-step="space"]')!.getAttribute("aria-current")).toBe("step");
  });

  it("moves with Next and Back, without Back on the first step", async () => {
    const first = await setup();
    expect(first.root.querySelector(".back")).toBeNull();
    buttonNamed(first.root, "Next").click();
    expect(first.onboarding.move).toHaveBeenCalledWith(1);
    const later = await setup("agent");
    buttonNamed(later.root, "Back").click();
    expect(later.onboarding.move).toHaveBeenCalledWith(-1);
  });

  it("finishes on the last step, with or without a new space", async () => {
    const { onboarding, root } = await setup("space");
    expect(root.querySelector(".next")).toBeNull();
    buttonNamed(root, "Finish").click();
    expect(onboarding.finish).toHaveBeenLastCalledWith();
    buttonNamed(root, 'Finish and open "New space"').click();
    expect(onboarding.finish).toHaveBeenLastCalledWith(true);
  });

  it('closes at once with "Set up later"', async () => {
    const { onboarding, root } = await setup();
    buttonNamed(root, "Set up later").click();
    expect(onboarding.dismiss).toHaveBeenCalledOnce();
  });

  it("asks on Escape before skipping; Escape again goes back", async () => {
    const { onboarding, root, settle } = await setup();
    press("Escape");
    await settle();
    expect(root.textContent).toContain("Skip setup?");
    expect(onboarding.dismiss).not.toHaveBeenCalled();
    expect(document.activeElement?.textContent?.trim()).toBe("Keep setting up");
    press("Escape");
    await settle();
    expect(root.textContent).not.toContain("Skip setup?");
    expectFocusInside(root);
    expect(onboarding.dismiss).not.toHaveBeenCalled();
  });

  it("asks for the close icon too, and skips on the answer", async () => {
    const { onboarding, root, settle } = await setup();
    root.querySelector<HTMLButtonElement>(".dialog-close")!.click();
    await settle();
    buttonNamed(root, "Skip setup").click();
    expect(onboarding.dismiss).toHaveBeenCalledOnce();
  });

  it("takes the focus on open and gives it back on close", async () => {
    const opener = focusOpener();
    const { root, step, settle } = await setup(null);
    step.set("tools");
    await settle();
    expectFocusInside(root);
    step.set(null);
    await settle();
    expect(document.activeElement).toBe(opener);
  });
});
