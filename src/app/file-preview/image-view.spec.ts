// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { tauri } from "../core/tauri.mock";
import { FilePreview } from "./file-preview";
import type { FilePreviewData } from "./preview-model";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

const blobs = new Map<string, Blob>();
const revoked: string[] = [];
const original = { create: URL.createObjectURL, revoke: URL.revokeObjectURL };

beforeEach(() => {
  tauri.reset();
  TestBed.resetTestingModule();
  blobs.clear();
  revoked.length = 0;
  URL.createObjectURL = (blob) => {
    const url = `blob:test/${blobs.size + 1}`;
    blobs.set(url, blob as Blob);
    return url;
  };
  URL.revokeObjectURL = (url) => void revoked.push(url);
});

afterEach(() => {
  URL.createObjectURL = original.create;
  URL.revokeObjectURL = original.revoke;
});

type Fixture = ReturnType<typeof TestBed.createComponent<FilePreview>>;

async function settle(f: Fixture) {
  for (let i = 0; i < 3; i++) {
    f.detectChanges();
    await new Promise<void>((r) => queueMicrotask(r));
    await f.whenStable();
  }
  f.detectChanges();
}

const image = (content: string, mime = "image/png"): FilePreviewData => ({
  state: "image",
  mime,
  data: btoa(content),
  size: content.length,
});

async function render(data: () => FilePreviewData, path = "/r/a.png") {
  tauri.answer("preview_read", data);
  const fixture = TestBed.createComponent(FilePreview);
  fixture.componentRef.setInput("path", path);
  await settle(fixture);
  return fixture;
}

const find = <T extends Element>(f: Fixture, selector: string) =>
  (f.nativeElement as HTMLElement).querySelector<T & HTMLElement>(selector)!;
const img = (f: Fixture) => find<HTMLImageElement>(f, "img");
const label = (f: Fixture, id: string) => find(f, `[data-testid="${id}"]`).textContent!.trim();

/** jsdom decodes no images: the pixel and layout size are set, then `load` is sent. */
async function load(f: Fixture, width: number, height: number, shown = width) {
  Object.defineProperties(img(f), {
    naturalWidth: { configurable: true, value: width },
    naturalHeight: { configurable: true, value: height },
    clientWidth: { configurable: true, value: shown },
  });
  img(f).dispatchEvent(new Event("load"));
  await settle(f);
}

/** The zoom option with this label: its button of the select button. */
const option = (f: Fixture, name: string) =>
  [
    ...(f.nativeElement as HTMLElement).querySelectorAll<HTMLElement>(
      "hx-select-button [aria-pressed]",
    ),
  ].find((b) => b.textContent!.trim() === name)!;
const pressed = (f: Fixture) =>
  ["Fit", "100 %"].filter((name) => option(f, name).getAttribute("aria-pressed") === "true");

async function wheel(f: Fixture, deltaY: number) {
  const event = new WheelEvent("wheel", { deltaY, bubbles: true, cancelable: true });
  img(f).dispatchEvent(event);
  await settle(f);
  return event;
}

describe("the image preview", () => {
  it("shows the image from a blob URL with its type, bytes and pixel size", async () => {
    const f = await render(() => image("PNGBYTES"));
    expect(img(f).getAttribute("src")).toBe("blob:test/1");
    expect(img(f).getAttribute("alt")).toBe("a.png");
    const blob = blobs.get("blob:test/1")!;
    expect(blob.type).toBe("image/png");
    expect(await blob.text()).toBe("PNGBYTES");
    await load(f, 640, 480);
    expect(label(f, "dimensions")).toBe("640 × 480 px");
    expect(find(f, ".note")).toBeNull();
  });

  it("shows an SVG through an img, never as markup", async () => {
    const svg = '<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>';
    const f = await render(() => image(svg, "image/svg+xml"), "/r/a.svg");
    expect(img(f).getAttribute("src")).toBe("blob:test/1");
    expect(blobs.get("blob:test/1")!.type).toBe("image/svg+xml");
    expect(find(f, "app-image-view svg")).toBeNull();
    expect(find(f, "script")).toBeNull();
    expect(find(f, ".cm-content")).toBeNull();
  });

  it("starts fitted, and switches between 100 % and fit", async () => {
    const f = await render(() => image("x"));
    await load(f, 2000, 1000, 500);
    expect(img(f).classList).toContain("fit");
    expect(img(f).style.width).toBe("");
    expect(pressed(f)).toEqual(["Fit"]);
    option(f, "100 %").click();
    await settle(f);
    expect(img(f).classList).not.toContain("fit");
    expect(img(f).style.width).toBe("2000px");
    expect(label(f, "zoom")).toBe("100 %");
    expect(pressed(f)).toEqual(["100 %"]);
    option(f, "Fit").click();
    await settle(f);
    expect(img(f).classList).toContain("fit");
    expect(img(f).style.width).toBe("");
    expect(label(f, "zoom")).toBe("");
  });

  it("zooms with the wheel from the fitted scale, without scrolling", async () => {
    const f = await render(() => image("x"));
    await load(f, 2000, 1000, 500);
    const event = await wheel(f, -100);
    expect(event.defaultPrevented).toBe(true);
    // 25 % fitted, one notch in.
    expect(label(f, "zoom")).toBe("31 %");
    expect(pressed(f)).toEqual([]);
    expect(parseFloat(img(f).style.width)).toBeCloseTo(610.7, 1);
    await wheel(f, 100);
    expect(label(f, "zoom")).toBe("25 %");
    expect(parseFloat(img(f).style.width)).toBeCloseTo(500, 1);
  });

  it("leaves the wheel alone before the image is loaded", async () => {
    const f = await render(() => image("x"));
    const event = await wheel(f, -100);
    expect(event.defaultPrevented).toBe(false);
    expect(img(f).classList).toContain("fit");
  });

  it("zooms an SVG without a size from a default width", async () => {
    const f = await render(() => image("<svg/>", "image/svg+xml"), "/r/a.svg");
    await load(f, 0, 0);
    expect(label(f, "dimensions")).toBe("No pixel size");
    expect(img(f).classList).toContain("unsized");
    option(f, "100 %").click();
    await settle(f);
    expect(img(f).style.width).toBe("300px");
  });

  it("reloads the image on a change, keeps the zoom and frees the old URL", async () => {
    let current = image("one");
    const f = await render(() => current);
    await load(f, 100, 50);
    option(f, "100 %").click();
    await settle(f);
    current = image("two");
    tauri.emit("file-preview", { path: "/r/a.png" });
    await settle(f);
    expect(img(f).getAttribute("src")).toBe("blob:test/2");
    expect(await blobs.get("blob:test/2")!.text()).toBe("two");
    expect(revoked).toEqual(["blob:test/1"]);
    await load(f, 300, 200);
    expect(label(f, "dimensions")).toBe("300 × 200 px");
    expect(img(f).style.width).toBe("300px");
    f.destroy();
    expect(revoked).toEqual(["blob:test/1", "blob:test/2"]);
  });

  it("says that a broken image cannot be shown, and recovers on the next change", async () => {
    let current = image("half");
    const f = await render(() => current);
    img(f).dispatchEvent(new Event("error"));
    await settle(f);
    expect(find(f, '[role="alert"]').textContent).toContain("cannot be shown");
    expect(img(f).hidden).toBe(true);
    current = image("whole");
    tauri.emit("file-preview", { path: "/r/a.png" });
    await settle(f);
    expect(find(f, '[role="alert"]')).toBeNull();
    expect(img(f).hidden).toBe(false);
  });

  it("shows the notice of an image over the limit", async () => {
    const mib = 1024 * 1024;
    const f = await render(() => ({ state: "too_large", size: 21 * mib, limit: 20 * mib }));
    expect(find(f, ".note").textContent).toContain("the limit is 20 MiB");
    expect(img(f)).toBeNull();
    expect(blobs.size).toBe(0);
  });
});
