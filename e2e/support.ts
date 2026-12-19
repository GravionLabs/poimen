// Helpers of the UI tests (#1156). The step helpers (`ready`, `openPane`, `terminalShows`) are the
// ones of the screenshots (`scripts/screenshots/views.mjs`), not copies.
import { expect, type Locator, type Page } from "@playwright/test";
import { TIME } from "../scripts/screenshots/views.mjs";

export { button, openPane, ready, terminalShows } from "../scripts/screenshots/views.mjs";

/** One call of the app to the backend (`window.__demoCalls`). */
export interface Call {
  command: string;
  args?: Record<string, unknown>;
}

/** Collects what the page reports as broken: an uncaught error or a `console.error`. */
export function watchErrors(page: Page): () => string[] {
  const errors: string[] = [];
  page.on("pageerror", (err) => errors.push(`pageerror: ${err.message}`));
  page.on("console", (msg) => {
    if (msg.type() === "error") errors.push(`console.error: ${msg.text()}`);
  });
  return () => errors;
}

/** Saved UI state every test starts from (a wider sidebar, as the screenshots), not a first start. */
const SEEN = { sidebarWidth: 340, defaultsSeeded: true };

/** Sets `state` as the saved UI state, once: a reload keeps what the app saved. */
async function startFrom(page: Page, state: object = SEEN): Promise<() => string[]> {
  const errors = watchErrors(page);
  await page.clock.setFixedTime(Date.parse(TIME));
  await page.addInitScript((state) => {
    if (!localStorage.getItem("poimen.ui-state")) {
      localStorage.setItem("poimen.ui-state", state);
    }
  }, JSON.stringify(state));
  return errors;
}

/** Opens the app on the demo variant (canned data) with the fixed clock and more saved UI `state`. */
export async function openDemo(page: Page, state?: object): Promise<() => string[]> {
  const errors = await startFrom(page, { ...SEEN, ...state });
  await page.goto("/");
  return errors;
}

/** Opens the app on the fake variant: it answers only `answers` (fixed values by command). */
export async function openFake(
  page: Page,
  answers: Record<string, unknown>,
  state?: object,
): Promise<() => string[]> {
  const errors = await startFrom(page, state);
  await page.addInitScript((fake) => {
    window.__demoFake = fake;
  }, answers);
  await page.goto("/?backend=fake");
  return errors;
}

/** The commands the app called so far, in order. */
export const calls = (page: Page): Promise<Call[]> =>
  page.evaluate(() => (window as unknown as { __demoCalls?: Call[] }).__demoCalls ?? []);

/** Forgets the calls so far (a test asserts what one action called). */
export const clearCalls = (page: Page): Promise<void> =>
  page.evaluate(() => {
    (window as unknown as { __demoCalls?: Call[] }).__demoCalls = [];
  });

/** The commands the demo or fake had no answer for. */
export const failures = (page: Page): Promise<string[]> =>
  page.evaluate(() => (window as unknown as { __demoFailures?: string[] }).__demoFailures ?? []);

/** Fails with the names when a command had no answer. */
export async function expectNoFailures(page: Page): Promise<void> {
  expect([...new Set(await failures(page))]).toEqual([]);
}

// Geometry of the rendered page (#2134): jsdom measures no widths, heights or colors.

/** How many status bar items of `bar` overlap the one before them or leave the window. */
export const strayItems = (bar: Locator): Promise<number> =>
  bar.locator("hx-status-item").evaluateAll((items) => {
    const boxes = items
      .map((item) => item.getBoundingClientRect())
      .filter((b) => b.width > 0)
      .sort((a, b) => a.left - b.left);
    return boxes.filter(
      (b, i) => b.right > window.innerWidth || (i > 0 && b.left < boxes[i - 1].right),
    ).length;
  });

/**
 * Whether the whole text of `part` is visible, without an ellipsis. In fractions of a pixel: an
 * overflow too small for `scrollWidth` already draws the ellipsis.
 */
export const uncut = (part: Locator): Promise<boolean> =>
  part.evaluate((el) => {
    const text = document.createRange();
    text.selectNodeContents(el);
    return text.getBoundingClientRect().width <= el.getBoundingClientRect().width + 0.01;
  });

/**
 * What is wrong between the siblings of each row of `rows` that share a line: less than `minGap`
 * pixels between two of them (an overlap is a negative gap), or one that sticks out of the row.
 * Runs of text count as siblings; positioned and hidden children do not.
 */
export const gapProblems = (rows: Locator, minGap = 4): Promise<string[]> =>
  rows.evaluateAll((elements, min) => {
    interface Item {
      name: string;
      box: DOMRect;
    }
    const name = (el: Element): string =>
      `${el.localName}${[...el.classList].map((c) => `.${c}`).join("")}`;
    const items = (parent: Element): Item[] =>
      [...parent.childNodes].flatMap((node): Item[] => {
        if (node instanceof Text) {
          if (!node.textContent?.trim()) return [];
          const range = document.createRange();
          range.selectNodeContents(node);
          return [{ name: `"${node.textContent.trim()}"`, box: range.getBoundingClientRect() }];
        }
        if (!(node instanceof Element)) return [];
        const style = getComputedStyle(node);
        if (style.display === "contents") return items(node);
        if (style.position === "absolute" || style.position === "fixed") return [];
        if (style.visibility === "hidden") return [];
        const box = node.getBoundingClientRect();
        return box.width > 0 && box.height > 0 ? [{ name: name(node), box }] : [];
      });
    return elements.flatMap((row) => {
      const found: string[] = [];
      const children = items(row);
      const outer = row.getBoundingClientRect();
      const scrolls = getComputedStyle(row).overflowX !== "visible";
      children.forEach((a, i) => {
        if (!scrolls && outer.width > 0 && a.box.right > outer.right + 0.5) {
          found.push(`${name(row)}: ${a.name} sticks out by ${(a.box.right - outer.right) | 0}px`);
        }
        for (const b of children.slice(i + 1)) {
          const shared = Math.min(a.box.bottom, b.box.bottom) - Math.max(a.box.top, b.box.top);
          if (shared <= Math.min(a.box.height, b.box.height) / 2) continue;
          const gap = Math.max(b.box.left - a.box.right, a.box.left - b.box.right);
          if (gap < min - 0.1) {
            found.push(`${name(row)}: ${a.name} and ${b.name} are ${gap.toFixed(1)}px apart`);
          }
        }
      });
      return found;
    });
  }, minGap);

/** The buttons and select button options of one line of a row of `rows` that differ by over 1px. */
export const heightProblems = (rows: Locator): Promise<string[]> =>
  rows.evaluateAll((elements) =>
    elements.flatMap((row) => {
      const controls = [...row.querySelectorAll(".hx-button, .hx-select-button-option")]
        .map((el) => ({
          name: el.textContent?.trim() || el.getAttribute("aria-label") || el.localName,
          box: el.getBoundingClientRect(),
        }))
        .filter(({ box }) => box.width > 0 && box.height > 0);
      return controls.flatMap((a, i) =>
        controls.slice(i + 1).flatMap((b) => {
          const shared = Math.min(a.box.bottom, b.box.bottom) - Math.max(a.box.top, b.box.top);
          if (shared <= Math.min(a.box.height, b.box.height) / 2) return [];
          if (Math.abs(a.box.height - b.box.height) <= 1) return [];
          return [
            `"${a.name}" is ${a.box.height.toFixed(1)}px high, "${b.name}" ${b.box.height.toFixed(1)}px`,
          ];
        }),
      );
    }),
  );

/** A text below `root` that ends in an ellipsis. */
interface Cut {
  id: number;
  text: string;
  /** Whether a `title` or `aria-label` of the element or around it (inside `root`) has the whole text. */
  named: boolean;
  /** The pixels a flex row around it leaves unused. */
  room: number;
}

/**
 * What is wrong with the cut texts below `root`: no tooltip or accessible name with the whole text,
 * or cut although its row has room.
 */
export async function cutProblems(page: Page, root: Locator): Promise<string[]> {
  const cuts = await root.evaluateAll((roots) => {
    const normal = (text: string | null): string => (text ?? "").replace(/\s+/g, " ").trim();
    const px = (value: string): number => parseFloat(value) || 0;
    /** The width of a flex row that no child takes; spacers without content count as unused. */
    const unused = (row: Element): number => {
      const style = getComputedStyle(row);
      if (!style.display.includes("flex") || style.flexDirection !== "row") return 0;
      const taken = [...row.children].flatMap((child) => {
        const own = getComputedStyle(child);
        const box = child.getBoundingClientRect();
        if (own.position === "absolute" || own.position === "fixed" || box.width === 0) return [];
        if (!child.childNodes.length && own.flexGrow !== "0") return [];
        return [box.width + px(own.marginLeft) + px(own.marginRight)];
      });
      const inner = row.clientWidth - px(style.paddingLeft) - px(style.paddingRight);
      const gaps = px(style.columnGap) * Math.max(0, row.children.length - 1);
      return inner - gaps - taken.reduce((sum, width) => sum + width, 0);
    };
    let id = 0;
    return roots.flatMap((top) =>
      [top, ...top.querySelectorAll("*")].flatMap((el): Cut[] => {
        const style = getComputedStyle(el);
        const box = el.getBoundingClientRect();
        if (style.textOverflow !== "ellipsis" || style.visibility === "hidden") return [];
        const range = document.createRange();
        range.selectNodeContents(el);
        const inner = box.width - px(style.paddingLeft) - px(style.paddingRight);
        if (box.width === 0 || range.getBoundingClientRect().width <= inner + 0.01) return [];
        const text = normal(el.textContent);
        let named = false;
        let room = 0;
        for (let at: Element | null = el; at && top.contains(at); at = at.parentElement) {
          named ||= ["title", "aria-label"].some((a) => normal(at.getAttribute(a)).includes(text));
          if (at !== el) room = Math.max(room, unused(at));
        }
        el.setAttribute("data-e2e-cut", String(++id));
        return [{ id, text, named, room }];
      }),
    );
  });
  const found: string[] = [];
  for (const { id, text, named, room } of cuts) {
    if (room > 1) found.push(`"${text}" is cut while its row has ${room.toFixed(1)}px of room`);
    if (named) continue;
    await page.locator(`[data-e2e-cut="${id}"]`).hover();
    const tooltip = page.getByRole("tooltip").filter({ hasText: text });
    const shown = await tooltip.waitFor({ timeout: 2000 }).then(
      () => true,
      () => false,
    );
    if (!shown) found.push(`"${text}" is cut without a tooltip or an accessible name`);
    await page.mouse.move(0, 0);
    await expect(page.getByRole("tooltip")).toHaveCount(0);
  }
  return found;
}

/** The contrast of the label of each of `buttons` against what is painted behind it (WCAG). */
export const contrasts = (buttons: Locator): Promise<{ label: string; ratio: number }[]> =>
  buttons.evaluateAll((elements) => {
    // A canvas reads every CSS color syntax and blends the translucent ones.
    const canvas = document.createElement("canvas").getContext("2d", { willReadFrequently: true })!;
    const paint = (color: string): number => {
      canvas.fillStyle = color;
      canvas.fillRect(0, 0, 1, 1);
      const [r, g, b] = [...canvas.getImageData(0, 0, 1, 1).data].map((c) => {
        const s = c / 255;
        return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
      });
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    };
    return elements
      .filter((el) => el.getBoundingClientRect().width > 0 && !el.matches(":disabled"))
      .map((el) => {
        const chain: Element[] = [];
        for (let at: Element | null = el; at; at = at.parentElement) chain.unshift(at);
        let behind = paint("#fff");
        for (const at of chain) behind = paint(getComputedStyle(at).backgroundColor);
        const text = paint(getComputedStyle(el).color);
        const ratio = (Math.max(text, behind) + 0.05) / (Math.min(text, behind) + 0.05);
        return { label: el.textContent?.trim() ?? "", ratio };
      });
  });
