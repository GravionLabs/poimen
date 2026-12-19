// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { Bridge } from "../bridge";
import { Snapshot } from "./machine-model";
import { MachineSpaces } from "./machine-spaces";

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});
afterEach(() => TestBed.resetTestingModule());

const SNAPSHOT: Snapshot = {
  spaces: [{ id: "s1", name: "api" }],
  terminals: [
    { id: "t1", space_id: "s1", name: "claude", status: "running", agent: { status: "done" } },
    { id: "t2", space_id: "s1", name: "shell", status: "running" },
  ],
};

describe("MachineSpaces", () => {
  it("offers agent actions only while the machine is connected, and only to agents", () => {
    TestBed.configureTestingModule({ providers: [{ provide: Bridge, useValue: {} }] });
    const fixture = TestBed.createComponent(MachineSpaces);
    fixture.componentRef.setInput("snapshot", SNAPSHOT);
    fixture.componentRef.setInput("machineId", "studio");
    fixture.componentRef.setInput("live", false);
    fixture.detectChanges();
    const el = fixture.nativeElement as HTMLElement;
    const actions = () => el.querySelectorAll("app-agent-actions").length;
    expect(el.querySelectorAll(".terminal").length).toBe(2);
    expect(actions()).toBe(0);

    fixture.componentRef.setInput("live", true);
    fixture.detectChanges();
    expect(actions()).toBe(1);
  });
});
