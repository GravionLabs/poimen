import {
  ChangeDetectionStrategy,
  Component,
  type ElementRef,
  Input,
  ViewChild,
  computed,
  effect,
  signal,
  untracked,
} from "@angular/core";
import { HxMessage, HxSelectButton } from "@gravionlabs/helix-ui";
import { decodeBase64, wheelScale } from "./preview-model";

/** `fit` shrinks the image into the view; a number is the scale (1 = 100 %). */
type Zoom = "fit" | number;

interface PixelSize {
  width: number;
  height: number;
}

/** The width a zoom starts from for an SVG without a size of its own (the CSS default). */
const FALLBACK_WIDTH = 300;

/**
 * One image of the file preview (#1331), shown from a `blob:` URL through an `<img>`, so an SVG
 * is a picture: its scripts never run and its markup never enters the page. Zoom: fit, 100 % and
 * the wheel. A new content keeps the zoom.
 */
@Component({
  selector: "app-image-view",
  imports: [HxMessage, HxSelectButton],
  templateUrl: "./image-view.html",
  styles: `
    :host {
      display: flex;
      flex-direction: column;
      min-height: 0;
      min-width: 0;
    }
    .bar {
      display: flex;
      align-items: center;
      gap: var(--h-space-2);
      padding: var(--h-space-1) var(--h-space-2);
      font-size: var(--h-font-size-xs);
      color: var(--h-text-muted-color);
    }
    .spacer {
      flex: 1;
    }
    .canvas {
      flex: 1;
      min-height: 0;
      display: flex;
      overflow: auto;
    }
    /* Auto margins center a small image and keep a large one scrollable to its edges. */
    img {
      flex: none;
      margin: auto;
    }
    img.fit {
      max-width: 100%;
      max-height: 100%;
      object-fit: contain;
    }
    img.fit.unsized {
      width: 100%;
      height: 100%;
    }
    .problem {
      margin: auto;
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ImageView {
  /** Decorator inputs: the specs run without the compiler transform. */
  @Input({ required: true }) set name(value: string) {
    this.fileName.set(value);
  }
  @Input({ required: true }) set mime(value: string) {
    this.type.set(value);
  }
  /** The file in base64. */
  @Input({ required: true }) set data(value: string) {
    this.content.set(value);
  }
  @ViewChild("image") private image?: ElementRef<HTMLImageElement>;

  protected readonly fileName = signal("");
  private readonly type = signal("");
  private readonly content = signal("");

  protected readonly url = signal<string | null>(null);
  protected readonly zoom = signal<Zoom>("fit");
  /** The pixel size of the loaded image; 0 × 0 for an SVG without one. */
  protected readonly size = signal<PixelSize | null>(null);
  protected readonly failed = signal(false);

  protected readonly zoomOptions = [
    { label: "Fit", value: "fit" },
    { label: "100 %", value: "full" },
  ];
  /** The selected option; none while the wheel set another scale. */
  protected readonly choice = computed(() => {
    const zoom = this.zoom();
    return zoom === "fit" ? "fit" : zoom === 1 ? "full" : null;
  });
  protected readonly unsized = computed(() => this.size()?.width === 0);
  protected readonly dimensions = computed(() => {
    const size = this.size();
    if (!size) return "";
    return size.width && size.height ? `${size.width} × ${size.height} px` : "No pixel size";
  });
  /** The CSS width of a scaled image; `null` while it fits. The height follows. */
  protected readonly width = computed(() => {
    const zoom = this.zoom();
    if (zoom === "fit") return null;
    return (this.size()?.width || FALLBACK_WIDTH) * zoom;
  });
  protected readonly percent = computed(() => {
    const zoom = this.zoom();
    return zoom === "fit" ? "" : `${Math.round(zoom * 100)} %`;
  });

  constructor() {
    effect((onCleanup) => {
      const type = this.type();
      const content = this.content();
      if (!type) return;
      const url = untracked(() => {
        this.failed.set(false);
        try {
          return URL.createObjectURL(new Blob([decodeBase64(content)], { type }));
        } catch {
          this.failed.set(true);
          return null;
        }
      });
      this.url.set(url);
      onCleanup(() => {
        if (url) URL.revokeObjectURL(url);
      });
    });
  }

  protected choose(choice: "fit" | "full"): void {
    this.zoom.set(choice === "fit" ? "fit" : 1);
  }

  protected loaded(): void {
    const image = this.image?.nativeElement;
    if (image) this.size.set({ width: image.naturalWidth, height: image.naturalHeight });
  }

  protected broken(): void {
    this.size.set(null);
    this.failed.set(true);
  }

  protected wheel(event: WheelEvent): void {
    if (!this.size()) return;
    event.preventDefault();
    this.zoom.set(wheelScale(this.currentScale(), event.deltaY, event.deltaMode));
  }

  /** The scale on screen: while the image fits, it is read from its laid out width. */
  private currentScale(): number {
    const zoom = this.zoom();
    if (zoom !== "fit") return zoom;
    const shown = this.image?.nativeElement.clientWidth ?? 0;
    const natural = this.size()?.width || FALLBACK_WIDTH;
    return shown ? shown / natural : 1;
  }
}
