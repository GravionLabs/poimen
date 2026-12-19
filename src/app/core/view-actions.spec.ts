import { signal } from "@angular/core";
import { describe, expect, it, vi } from "vitest";
import { runTabAction } from "./view-actions";

describe("runTabAction", () => {
  const tabs = () => ({
    activeId: signal<string | null>("p1"),
    close: vi.fn(),
    closeAll: vi.fn(),
    split: vi.fn(),
    cycle: vi.fn(),
  });

  it("steps through the panes of the active tab for the pane focus actions", () => {
    const steps: number[] = [];
    const step = (delta: 1 | -1): void => void steps.push(delta);
    expect(runTabAction(tabs(), step, "focusNextPane")).toBe(true);
    expect(runTabAction(tabs(), step, "focusPreviousPane")).toBe(true);
    expect(steps).toEqual([1, -1]);
  });

  it("closes, splits and cycles the tabs, and leaves other actions to the app", () => {
    const t = tabs();
    const step = vi.fn();
    for (const action of ["closeTab", "splitDown", "previousTab"] as const) {
      runTabAction(t, step, action);
    }
    expect(t.close).toHaveBeenCalledWith("p1");
    expect(t.split).toHaveBeenCalledWith("p1", "column");
    expect(t.cycle).toHaveBeenCalledWith(-1);
    expect(runTabAction(t, step, "refresh")).toBe(false);
  });
});
