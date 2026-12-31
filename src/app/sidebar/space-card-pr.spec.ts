// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { By } from "@angular/platform-browser";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { HxTooltip, type HxTreeNode } from "@gravionlabs/helix-ui";
import { beforeAll, describe, expect, it } from "vitest";
import { appearance, bundled, contrast, deriveTokens, mixSrgb } from "../core/color-scheme";
import { Machines } from "../core/machines";
import { PullWatch, type PullWatchInfo } from "../core/pull-watch";
import { SpacesStore } from "../core/spaces-store";
import { UI_STORAGE } from "../core/ui-state";
import { helixTokens, paint } from "../ui/css-paint.mock";
import { PullWatchMark } from "../ui/pull-watch/pull-watch-mark";
import { SpaceCard } from "./space-card";
import { inlineSpaceCard } from "./space-card.mock";
import type { SpaceData } from "./space-nodes";

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized
  }
});

// The pull request chip (#1431): theme tokens only, readable in every bundled scheme.
const css = readFileSync("src/app/sidebar/space-card.css", "utf8");
const tones = {
  passing: "--term-ansi-2",
  failing: "--term-ansi-1",
  pending: "--term-ansi-3",
};
const found = /--check-ring: color-mix\(in srgb, var\(--check-tone\) (\d+)%/.exec(css);
const share = Number(found?.[1]) / 100;
const { light, dark } = helixTokens();

describe("space card pull request tint", () => {
  it.each(Object.entries(tones))("tints %s checks with a theme token", (checks, token) => {
    expect(css).toContain(`.pr-chip[data-checks="${checks}"] {\n  --check-tone: var(${token});`);
  });

  it("draws the chip opaque on its container, with the number in the text color", () => {
    const rule = /\n\.pr-chip \{([^}]*)\}/.exec(css)?.[1];
    expect(rule).toContain("background: var(--h-content-background);");
    const styles = readFileSync("src/styles/control-colors.css", "utf8");
    expect(styles).toContain("--h-button-text-secondary-color: var(--h-text-color);");
  });

  it("leaves the paint of the button to Helix", () => {
    const rules = [...css.matchAll(/([^{}]*\.pr-link[^{}]*)\{([^}]*)\}/g)];
    expect(rules.length).toBeGreaterThan(0);
    for (const [, selector, body] of rules) {
      expect(body, selector.trim()).not.toMatch(
        /(?<![-\w])(background|color|box-shadow|border(-radius)?|text-decoration)\s*:/,
      );
    }
  });

  it.each([...bundled.keys()])("keeps the number at AA and the check icon at 3:1 in %s", (name) => {
    const scheme = bundled.get(name)!;
    const derived: Record<string, string> = deriveTokens(scheme);
    const vars = {
      ...(appearance(scheme) === "dark" ? dark : light),
      ...derived,
    };
    const ground = derived["--h-content-background"];
    const text = paint("var(--h-text-color)", vars, ground);
    expect(contrast(text, ground)).toBeGreaterThanOrEqual(4.5);
    for (const token of Object.values(tones)) {
      const icon = mixSrgb(derived[token], text, share);
      expect(contrast(icon, ground), token).toBeGreaterThanOrEqual(3);
    }
  });
});

describe("space card of a watched pull request (#2583)", () => {
  const workspace = {
    space_id: "s1",
    label: "api",
    number: 1,
    agent_status: "idle" as const,
  };
  const watch = (over: Partial<PullWatchInfo> = {}): PullWatchInfo => ({
    space_id: "s1",
    host: "github.com",
    repo: "o/r",
    number: 12,
    since_ms: 1,
    terminal_id: "t1",
    prompts: 0,
    ...over,
  });

  function card(first: PullWatchInfo[]) {
    const watches = signal(new Map(first.map((w) => [w.space_id, w])));
    TestBed.resetTestingModule();
    TestBed.configureTestingModule({
      providers: [
        { provide: PullWatch, useValue: { watches } },
        { provide: Machines, useValue: { machines: signal([]) } },
        {
          provide: SpacesStore,
          useValue: {
            spaces: signal([]),
            remoteSpaces: () => [],
            pinnedSpaces: signal([]),
          },
        },
        {
          provide: UI_STORAGE,
          useValue: { getItem: () => null, setItem: () => undefined },
        },
      ],
    });
    inlineSpaceCard();
    const fixture = TestBed.createComponent(SpaceCard);
    fixture.componentInstance.node = {
      key: "workspace:s1",
      label: "api",
      children: [],
      data: { kind: "workspace", status: "idle", lines: [[]], workspace },
    } as unknown as HxTreeNode<SpaceData>;
    fixture.detectChanges();
    const mark = () =>
      (fixture.nativeElement as HTMLElement).querySelector(".head app-pull-watch-mark app-icon");
    const tooltip = () =>
      fixture.debugElement
        .query(By.directive(PullWatchMark))
        .query(By.directive(HxTooltip))
        .injector.get(HxTooltip)
        .text();
    return { fixture, watches, mark, tooltip };
  }

  it("marks a watch with its accessible name and tooltip, and changes when it ended", () => {
    const { fixture, watches, mark, tooltip } = card([watch()]);
    expect(mark()!.getAttribute("role")).toBe("img");
    expect(mark()!.getAttribute("aria-label")).toBe("Watching pull request #12");
    expect(tooltip()).toBe("Watching pull request #12");
    const eye = mark()!.innerHTML;
    watches.set(new Map([["s1", watch({ ended: "merged" })]]));
    fixture.detectChanges();
    const ended = "Watch of pull request #12 ended: the pull request was merged.";
    expect(mark()!.getAttribute("aria-label")).toBe(ended);
    expect(tooltip()).toBe(ended);
    expect(mark()!.innerHTML).not.toBe(eye);
  });

  it("marks nothing for a space without a watch", () => {
    expect(card([watch({ space_id: "s2" })]).mark()).toBeNull();
  });
});
