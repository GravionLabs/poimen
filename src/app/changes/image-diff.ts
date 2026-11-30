import {
  ChangeDetectionStrategy,
  Component,
  Input,
  computed,
  effect,
  inject,
  signal,
  untracked,
} from "@angular/core";
import { HxMessage, HxSelectButton, HxSlider } from "@gravionlabs/helix-ui";
import { UiState, type ImageDiffMode } from "../core/ui-state";
import { decodeBase64, formatSize } from "../file-preview/preview-model";
import type { FileContent, ImageSide } from "./changes";

export type ImageContent = Extract<FileContent, { state: "image" | "image_too_large" }>;

interface PixelSize {
  width: number;
  height: number;
}

const MODE_LABEL: Record<ImageDiffMode, string> = {
  split: "Side by side",
  swipe: "Swipe",
  onion: "Onion skin",
};

/**
 * One version of the image: its `blob:` URL (revoked on a new content and on destroy) and the
 * pixel size once the `<img>` loaded it. Call in an injection context.
 */
function version(id: "old" | "new") {
  const source = signal<ImageSide | null>(null);
  const url = signal<string | null>(null);
  const size = signal<PixelSize | null>(null);
  const failed = signal(false);
  // Strings compare by value: reading the same file again keeps the URL.
  const data = computed(() => source()?.data ?? null);
  const mime = computed(() => source()?.mime ?? "");
  effect((onCleanup) => {
    const content = data();
    const type = mime();
    const made = untracked(() => {
      size.set(null);
      failed.set(false);
      if (content === null) return null;
      try {
        return URL.createObjectURL(new Blob([decodeBase64(content)], { type }));
      } catch {
        failed.set(true);
        return null;
      }
    });
    url.set(made);
    onCleanup(() => {
      if (made) URL.revokeObjectURL(made);
    });
  });
  return { id, title: id === "old" ? "Old" : "New", source, url, size, failed };
}

/**
 * The diff of a changed image (#1332): old and new side by side, as a swipe (old left of the
 * divider, new right of it) or as onion skin (the new one over the old one with an opacity). An
 * added or deleted image shows its one side, one over the cap a note. The chosen mode is kept in
 * `UiState`. Like the file preview it shows `blob:` URLs through `<img>`.
 */
@Component({
  selector: "app-image-diff",
  imports: [HxMessage, HxSelectButton, HxSlider],
  templateUrl: "./image-diff.html",
  styles: `
    :host {
      flex: 1;
      display: flex;
      flex-direction: column;
      min-height: 0;
      min-width: 0;
    }
    .bar {
      display: flex;
      align-items: center;
      flex-wrap: wrap;
      gap: var(--h-space-3);
      padding: var(--h-space-1) var(--h-space-2);
      color: var(--h-text-muted-color);
    }
    .spacer {
      flex: 1;
    }
    .note {
      margin: auto;
      max-width: 420px;
      text-align: center;
      color: var(--h-text-muted-color);
    }
    hx-slider {
      width: 160px;
    }
    .sides {
      flex: 1;
      min-height: 0;
      display: flex;
      gap: var(--h-space-2);
      padding: var(--h-space-2);
    }
    figure {
      flex: 1;
      min-width: 0;
      min-height: 0;
      margin: 0;
      display: flex;
      flex-direction: column;
      align-items: center;
      gap: var(--h-space-1);
    }
    figcaption {
      color: var(--h-text-muted-color);
    }
    .holder {
      flex: 1;
      min-height: 0;
      align-self: stretch;
      display: flex;
      overflow: auto;
    }
    .holder img {
      margin: auto;
      max-width: 100%;
      max-height: 100%;
      object-fit: contain;
    }
    /* The frame fits both ways into the stage, so both layers keep one scale. */
    .stage {
      flex: 1;
      min-height: 0;
      display: flex;
      margin: var(--h-space-2);
      container-type: size;
    }
    .frame {
      position: relative;
      margin: auto;
    }
    .layer {
      position: absolute;
      inset: 0;
    }
    .layer img {
      position: absolute;
      top: 0;
      left: 0;
    }
    .divider {
      position: absolute;
      top: 0;
      bottom: 0;
      border-left: 1px solid var(--h-text-color);
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ImageDiff {
  private readonly ui = inject(UiState);
  protected readonly before = version("old");
  protected readonly after = version("new");

  /** Decorator inputs: the specs run without the compiler transform. */
  @Input({ required: true }) set name(value: string) {
    this.fileName.set(value);
  }
  @Input({ required: true }) set content(value: ImageContent) {
    const image = value.state === "image" ? value : null;
    this.tooLarge.set(value.state === "image_too_large" ? value : null);
    this.before.source.set(image?.old ?? null);
    this.after.source.set(image?.new ?? null);
  }

  protected readonly fileName = signal("");
  protected readonly tooLarge = signal<Extract<ImageContent, { limit: number }> | null>(null);
  protected readonly formatSize = formatSize;
  /** The swipe divider or the opacity of the new image, in percent. */
  protected readonly position = signal(50);
  protected readonly mode = this.ui.imageDiffMode;
  protected readonly modeOptions = Object.entries(MODE_LABEL).map(([value, label]) => ({
    value,
    label,
  }));

  /** The versions the file has: both, or the one of an added or deleted file. */
  protected readonly versions = computed(() => [this.before, this.after].filter((v) => v.source()));
  protected readonly both = computed(() => this.versions().length === 2);
  /** Swipe and onion skin need two versions that can be shown. */
  protected readonly stacked = computed(
    () => this.both() && this.mode() !== "split" && !this.versions().some((v) => v.failed()),
  );
  /** The box that holds either version at its pixel size; 0 × 0 until they loaded. */
  protected readonly frame = computed<PixelSize>(() => {
    const sizes = this.versions().map((v) => v.size());
    return {
      width: Math.max(0, ...sizes.map((s) => s?.width ?? 0)),
      height: Math.max(0, ...sizes.map((s) => s?.height ?? 0)),
    };
  });
  protected readonly frameWidth = computed(() => {
    const { width, height } = this.frame();
    if (!width || !height) return "100%";
    return `min(${width}px, 100cqw, 100cqh * ${width / height})`;
  });
  protected readonly frameRatio = computed(() => {
    const { width, height } = this.frame();
    return width && height ? `${width} / ${height}` : "auto";
  });

  /** The width of a layer's image as a share of the frame. */
  protected share(size: PixelSize | null): number | null {
    const width = this.frame().width;
    return size && width ? (size.width / width) * 100 : null;
  }

  protected dimensions(size: PixelSize | null): string {
    return size ? `${size.width} × ${size.height} px` : "…";
  }

  protected choose(mode: ImageDiffMode): void {
    this.ui.setImageDiffMode(mode);
  }

  protected loaded(side: "old" | "new", event: Event): void {
    const image = event.target as HTMLImageElement;
    const target = side === "old" ? this.before : this.after;
    target.size.set({ width: image.naturalWidth, height: image.naturalHeight });
  }

  protected broken(side: "old" | "new"): void {
    (side === "old" ? this.before : this.after).failed.set(true);
  }
}
