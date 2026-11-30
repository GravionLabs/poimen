// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { Attention } from "../core/attention";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { UI_STATE_KEY, UI_STORAGE, type UiStorage } from "../core/ui-state";
import type { ChangeList, FileContent, ImageSide } from "./changes";
import { ChangesView } from "./changes-view";
import { ImageDiff } from "./image-diff";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

const blobs = new Map<string, Blob>();
const revoked: string[] = [];
const original = { create: URL.createObjectURL, revoke: URL.revokeObjectURL };
const stored = new Map<string, string>();
const storage: UiStorage = {
  getItem: (key) => stored.get(key) ?? null,
  setItem: (key, value) => void stored.set(key, value),
};

beforeEach(() => {
  tauri.reset();
  stored.clear();
  blobs.clear();
  revoked.length = 0;
  URL.createObjectURL = (blob) => {
    const url = `blob:test/${blobs.size + 1}`;
    blobs.set(url, blob as Blob);
    return url;
  };
  URL.revokeObjectURL = (url) => void revoked.push(url);
  TestBed.configureTestingModule({
    providers: [
      { provide: UI_STORAGE, useValue: storage },
      { provide: SpacesStore, useValue: { panes: signal(new Map()) } },
      { provide: Attention, useValue: new Attention() },
    ],
  });
});

afterEach(() => {
  TestBed.resetTestingModule();
  URL.createObjectURL = original.create;
  URL.revokeObjectURL = original.revoke;
});

const side = (content: string, mime = "image/png"): ImageSide => ({
  mime,
  data: btoa(content),
  size: content.length,
});

interface Rendered {
  nativeElement: HTMLElement;
  detectChanges(): void;
  whenStable(): Promise<unknown>;
}

async function settle(f: Rendered) {
  for (let i = 0; i < 3; i++) {
    f.detectChanges();
    await new Promise<void>((r) => queueMicrotask(r));
    await f.whenStable();
  }
  f.detectChanges();
}

async function render(old: ImageSide | null, next: ImageSide | null) {
  const f = TestBed.createComponent(ImageDiff);
  f.componentRef.setInput("name", "logo.png");
  f.componentRef.setInput("content", { state: "image", old, new: next });
  await settle(f);
  return f;
}

const both = () => render(side("OLD"), side("NEWER", "image/webp"));
const find = (f: Rendered, selector: string) =>
  f.nativeElement.querySelector<HTMLElement>(selector)!;
const img = (f: Rendered, alt: string) => find(f, `img[alt="${alt} logo.png"]`);
const label = (f: Rendered, id: string) => find(f, `[data-testid="${id}"]`).textContent!.trim();
const option = (f: Rendered, name: string) =>
  [...f.nativeElement.querySelectorAll<HTMLElement>("hx-select-button [aria-pressed]")].find(
    (b) => b.textContent!.trim() === name,
  )!;

async function mode(f: Rendered, name: string) {
  option(f, name).click();
  await settle(f);
}

/** jsdom decodes no images: the pixel size is set, then `load` is sent. */
async function load(f: Rendered, alt: string, width: number, height: number) {
  Object.defineProperties(img(f, alt), {
    naturalWidth: { configurable: true, value: width },
    naturalHeight: { configurable: true, value: height },
  });
  img(f, alt).dispatchEvent(new Event("load"));
  await settle(f);
}

async function slide(f: Rendered, value: number) {
  const range = find(f, "hx-slider input") as HTMLInputElement;
  range.value = String(value);
  range.dispatchEvent(new Event("input", { bubbles: true }));
  await settle(f);
}

const storedMode = () => JSON.parse(stored.get(UI_STATE_KEY) ?? "{}").imageDiffMode;

describe("the image diff", () => {
  it("shows old and new side by side from blob URLs, with both pixel sizes", async () => {
    const f = await both();
    expect(img(f, "Old").getAttribute("src")).toBe("blob:test/1");
    expect(img(f, "New").getAttribute("src")).toBe("blob:test/2");
    expect(blobs.get("blob:test/1")!.type).toBe("image/png");
    expect(await blobs.get("blob:test/1")!.text()).toBe("OLD");
    expect(blobs.get("blob:test/2")!.type).toBe("image/webp");
    expect(await blobs.get("blob:test/2")!.text()).toBe("NEWER");
    await load(f, "Old", 20, 10);
    await load(f, "New", 40, 30);
    expect(label(f, "size-old")).toBe("Old: 20 × 10 px");
    expect(label(f, "size-new")).toBe("New: 40 × 30 px");
    expect(option(f, "Side by side").getAttribute("aria-pressed")).toBe("true");
    expect(f.nativeElement.querySelectorAll("figure")).toHaveLength(2);
    expect(find(f, "hx-slider")).toBeNull();
  });

  it("swipes between the versions with the slider and keeps the choice", async () => {
    const f = await both();
    await mode(f, "Swipe");
    await load(f, "Old", 20, 10);
    await load(f, "New", 40, 30);
    expect(storedMode()).toBe("swipe");
    expect(f.nativeElement.querySelectorAll("figure")).toHaveLength(0);
    expect(find(f, "hx-slider input").getAttribute("aria-label")).toBe("Swipe position");
    // Both at one scale: the narrower one takes half of the frame of the wider one.
    expect(img(f, "Old").style.width).toBe("50%");
    expect(img(f, "New").style.width).toBe("100%");
    await slide(f, 30);
    expect(find(f, ".layer.old").style.clipPath).toBe("inset(0px 70% 0px 0px)");
    expect(find(f, ".layer.new").style.clipPath).toBe("inset(0px 0px 0px 30%)");
    expect(find(f, ".divider").style.left).toBe("30%");
    expect(find(f, ".layer.new").style.opacity).toBe("");
    expect(label(f, "size-old")).toBe("Old: 20 × 10 px");
    expect(label(f, "size-new")).toBe("New: 40 × 30 px");
  });

  it("fades the new version over the old one as onion skin", async () => {
    const f = await both();
    await mode(f, "Onion skin");
    expect(storedMode()).toBe("onion");
    expect(find(f, "hx-slider input").getAttribute("aria-label")).toBe("Opacity of the new image");
    expect(find(f, ".layer.new").style.opacity).toBe("0.5");
    await slide(f, 80);
    expect(find(f, ".layer.new").style.opacity).toBe("0.8");
    expect(find(f, ".layer.new").style.clipPath).toBe("");
    expect(find(f, ".divider")).toBeNull();
    await mode(f, "Side by side");
    expect(storedMode()).toBeUndefined();
    expect(f.nativeElement.querySelectorAll("figure")).toHaveLength(2);
  });

  it("starts in the stored mode", async () => {
    stored.set(UI_STATE_KEY, JSON.stringify({ imageDiffMode: "onion" }));
    const f = await both();
    expect(option(f, "Onion skin").getAttribute("aria-pressed")).toBe("true");
    expect(find(f, ".stage")).not.toBeNull();
  });

  it.each([
    ["Added", "New", null, side("NEW")],
    ["Deleted", "Old", side("OLD"), null],
  ])("shows the one side of an %s image in any mode", async (word, alt, old, next) => {
    stored.set(UI_STATE_KEY, JSON.stringify({ imageDiffMode: "swipe" }));
    const f = await render(old, next);
    await load(f, alt, 8, 4);
    expect(label(f, "one-side")).toBe(word);
    expect(label(f, `size-${alt.toLowerCase()}`)).toBe(`${alt}: 8 × 4 px`);
    expect(f.nativeElement.querySelectorAll("img")).toHaveLength(1);
    expect(f.nativeElement.querySelector("hx-select-button")).toBeNull();
    expect(f.nativeElement.querySelector("hx-slider")).toBeNull();
    expect(storedMode()).toBe("swipe");
  });

  it("says which version cannot be shown and leaves the other one", async () => {
    stored.set(UI_STATE_KEY, JSON.stringify({ imageDiffMode: "swipe" }));
    const f = await both();
    img(f, "Old").dispatchEvent(new Event("error"));
    await settle(f);
    expect(find(f, "hx-message").textContent).toContain("The old image cannot be shown");
    expect(find(f, "figure.old").hidden).toBe(true);
    expect(find(f, "figure.new").hidden).toBe(false);
  });

  it("reports content that is not base64", async () => {
    const f = await render(null, { mime: "image/png", data: "%%%", size: 3 });
    expect(find(f, "hx-message").textContent).toContain("The new image cannot be shown");
    expect(f.nativeElement.querySelector("img")).toBeNull();
  });

  it("replaces and revokes only the URL of a changed version, and all on destroy", async () => {
    const f = await both();
    const next = { state: "image", old: side("OLD"), new: side("OTHER") };
    f.componentRef.setInput("content", next);
    await settle(f);
    expect(revoked).toEqual(["blob:test/2"]);
    expect(img(f, "Old").getAttribute("src")).toBe("blob:test/1");
    expect(img(f, "New").getAttribute("src")).toBe("blob:test/3");
    expect(label(f, "size-new")).toBe("New: …");
    f.destroy();
    expect([...revoked].sort()).toEqual(["blob:test/1", "blob:test/2", "blob:test/3"]);
  });
});

describe("an image in the Changes tab", () => {
  const list: ChangeList = {
    base: "HEAD",
    scope: "base",
    from: "HEAD",
    files: [
      {
        path: "logo.png",
        old_path: null,
        status: "modified",
        additions: 0,
        deletions: 0,
        binary: true,
        staged: false,
        conflicted: false,
      },
    ],
  };

  async function view(content: FileContent) {
    tauri.answer("changes_list", () => list);
    tauri.answer("changes_file", () => content);
    const f = TestBed.createComponent(ChangesView);
    f.componentRef.setInput("dir", "/repo");
    await settle(f);
    // `@defer` loads on idle: wait until the block is there.
    await vi.waitFor(async () => {
      await settle(f);
      expect(
        f.nativeElement.querySelector("app-image-diff .bar, app-image-diff .note"),
      ).not.toBeNull();
    });
    return f;
  }

  it("shows the image diff instead of the binary note", async () => {
    const f = await view({ state: "image", old: side("OLD"), new: side("NEW") });
    expect(img(f, "Old")).not.toBeNull();
    expect(img(f, "New")).not.toBeNull();
    expect(f.nativeElement.querySelector(".diff .note")).toBeNull();
  });

  it("says why an image over the cap is not shown", async () => {
    const f = await view({ state: "image_too_large", size: 31457280, limit: 20971520 });
    expect(find(f, "app-image-diff .note").textContent!.replace(/\s+/g, " ").trim()).toBe(
      "Image too large to show (30.0 MiB, the limit is 20.0 MiB). Open the file in an external editor.",
    );
    expect(f.nativeElement.querySelector("img")).toBeNull();
    expect(f.nativeElement.querySelector("app-image-diff hx-select-button")).toBeNull();
  });
});
